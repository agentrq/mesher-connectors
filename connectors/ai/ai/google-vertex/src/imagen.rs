// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Images: `generateImage` with a Gemini image model (`generateContent`)
//! or an Imagen model (`:predict`), and Imagen's `editImage` and
//! `upscaleImage`. Imagen is retired: a project without access gets
//! Google's error, quoted.
//!
//! Imagen answers the bytes, base64, or with `storageUri` a `gs://` link
//! per image; the bytes become image blocks, the links resource links.

use mesher_connectors_kit::media::{
    decode_base64, encode_base64, link_block, media_block, structured_with,
};
use mesher_connectors_kit::{Failure, Transport, fetch};
use mesher_connectors_vertex::content::{FileInput, sniff};
use mesher_connectors_vertex::generate::decoded_len;
use mesher_connectors_vertex::{Model, PROVIDER, image, invalid};
use mesher_sdk::ToolResponse;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::Vertex;

/// The Imagen model `editImage` uses unless a call names one.
pub const DEFAULT_EDIT_MODEL: &str = "imagen-3.0-capability-001";

/// The Imagen model `upscaleImage` uses unless a call names one.
pub const DEFAULT_UPSCALE_MODEL: &str = "imagen-4.0-upscale-preview";

/// An image or video for Imagen or Veo: `{gcsUri}` for a `gs://` URI,
/// `{bytesBase64Encoded}` for bytes, with the media type when known.
pub fn media_input(file: &FileInput, at: &str) -> Result<Value, Failure> {
    let given = file
        .mime_type
        .as_deref()
        .map(str::trim)
        .filter(|mime| !mime.is_empty());
    match (&file.uri, &file.data) {
        (Some(uri), None) => {
            let uri = uri.trim();
            if !uri.starts_with("gs://") {
                return Err(invalid(format!(
                    "{at}.uri must be a gs:// URI; give other files as data"
                )));
            }
            let mut out = json!({ "gcsUri": uri });
            if let Some(mime) = given {
                out["mimeType"] = json!(mime);
            }
            Ok(out)
        }
        (None, Some(data)) => {
            let bytes = decode_base64(&format!("{at}.data"), data)?;
            if bytes.is_empty() {
                return Err(invalid(format!("{at}.data is empty")));
            }
            let mut out = json!({ "bytesBase64Encoded": encode_base64(&bytes) });
            if let Some(mime) = given.or_else(|| sniff(&bytes)) {
                out["mimeType"] = json!(mime);
            }
            Ok(out)
        }
        _ => Err(invalid(format!("{at} needs exactly one of uri or data"))),
    }
}

/// Imagen's options every image tool shares.
#[derive(Debug, Default)]
struct Options {
    number_of_images: Option<u32>,
    negative_prompt: Option<String>,
    seed: Option<i64>,
    storage_uri: Option<String>,
    output_mime_type: Option<String>,
    person_generation: Option<String>,
    safety_setting: Option<String>,
    add_watermark: Option<bool>,
    parameters: Option<Map<String, Value>>,
}

impl Options {
    /// The `parameters` these options set, then `extra`'s and the
    /// caller's own.
    fn parameters(self, extra: Map<String, Value>) -> Result<Value, Failure> {
        let mut out = Map::new();
        let mut put = |key: &str, value: Option<Value>| {
            if let Some(value) = value {
                out.insert(key.to_owned(), value);
            }
        };
        put("sampleCount", self.number_of_images.map(Value::from));
        put("negativePrompt", self.negative_prompt.map(Value::from));
        put("seed", self.seed.map(Value::from));
        if let Some(uri) = &self.storage_uri
            && !uri.starts_with("gs://")
        {
            return Err(invalid("storageUri must be a gs:// prefix"));
        }
        put("storageUri", self.storage_uri.map(Value::from));
        put(
            "outputOptions",
            self.output_mime_type
                .map(|mime| json!({ "mimeType": mime })),
        );
        put("personGeneration", self.person_generation.map(Value::from));
        put("safetySetting", self.safety_setting.map(Value::from));
        put("addWatermark", self.add_watermark.map(Value::from));
        out.extend(extra);
        out.extend(self.parameters.unwrap_or_default());
        Ok(Value::Object(out))
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PredictBody {
    #[serde(default)]
    predictions: Vec<Prediction>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Prediction {
    bytes_base64_encoded: Option<String>,
    gcs_uri: Option<String>,
    mime_type: Option<String>,
    rai_filtered_reason: Option<String>,
    prompt: Option<String>,
}

/// One image Imagen made: its bytes follow as an image block, or `uri` is
/// where it was stored.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ImageInfo {
    mime_type: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    bytes: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    uri: Option<String>,
}

/// An Imagen tool's answer.
#[expect(clippy::struct_field_names, reason = "the output schema's names")]
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Images {
    model: String,
    images: Vec<ImageInfo>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    filtered: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    enhanced_prompt: Option<String>,
}

/// Sends an Imagen `:predict` and reads the images.
fn predict(
    at: &Vertex,
    transport: &mut impl Transport,
    model: Model,
    instance: &Value,
    parameters: &Value,
) -> Result<ToolResponse, Failure> {
    let body = json!({ "instances": [instance], "parameters": parameters });
    let answer: PredictBody = fetch(transport, PROVIDER, at.api.post(&model, "predict", &body))?;
    let mut images = Vec::new();
    let mut blocks = Vec::new();
    let mut filtered = Vec::new();
    let mut enhanced_prompt = None;
    for (index, prediction) in answer.predictions.into_iter().enumerate() {
        if let Some(reason) = prediction.rai_filtered_reason {
            filtered.push(reason);
        }
        if prediction.prompt.is_some() {
            enhanced_prompt = prediction.prompt;
        }
        let mime = prediction
            .mime_type
            .unwrap_or_else(|| "image/png".to_owned());
        if let Some(data) = prediction.bytes_base64_encoded {
            blocks.push(media_block(
                &format!("vertex://images/{index}"),
                &mime,
                &data,
            ));
            images.push(ImageInfo {
                mime_type: mime,
                bytes: Some(decoded_len(&data)),
                uri: None,
            });
        } else if let Some(uri) = prediction.gcs_uri {
            blocks.push(link_block(&uri, &format!("image-{index}"), Some(&mime)));
            images.push(ImageInfo {
                mime_type: mime,
                bytes: None,
                uri: Some(uri),
            });
        }
    }
    structured_with(
        &Images {
            model: model.id,
            images,
            filtered,
            enhanced_prompt,
        },
        blocks,
    )
}

// ---- generateImage ----

/// `generateImage`'s input: Gemini's fields and Imagen's.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GenerateImage {
    prompt: String,
    model: Option<String>,
    image: Option<FileInput>,
    #[serde(default)]
    images: Vec<FileInput>,
    aspect_ratio: Option<String>,
    image_size: Option<String>,
    output_mime_type: Option<String>,
    image_config: Option<Map<String, Value>>,
    number_of_images: Option<u32>,
    negative_prompt: Option<String>,
    seed: Option<i64>,
    storage_uri: Option<String>,
    person_generation: Option<String>,
    safety_setting: Option<String>,
    add_watermark: Option<bool>,
    enhance_prompt: Option<bool>,
    parameters: Option<Map<String, Value>>,
}

/// Makes images: with Imagen when the model is an `imagen-` one, else
/// with a Gemini image model.
pub fn generate_image(
    at: &Vertex,
    transport: &mut impl Transport,
    input: GenerateImage,
) -> Result<ToolResponse, Failure> {
    let model = Model::pick(input.model, &at.api.image_model)?;
    if !model.id.starts_with("imagen") {
        if input.number_of_images.is_some()
            || input.negative_prompt.is_some()
            || input.seed.is_some()
            || input.storage_uri.is_some()
            || input.person_generation.is_some()
            || input.safety_setting.is_some()
            || input.add_watermark.is_some()
            || input.enhance_prompt.is_some()
            || input.parameters.is_some()
        {
            return Err(invalid(
                "numberOfImages, negativePrompt, seed, storageUri, personGeneration, safetySetting, addWatermark, enhancePrompt and parameters are for Imagen models; a Gemini image model takes imageConfig",
            ));
        }
        return image::generate_image(
            &at.api,
            transport,
            image::GenerateImage {
                prompt: input.prompt,
                model: Some(model.path),
                image: input.image,
                images: input.images,
                aspect_ratio: input.aspect_ratio,
                image_size: input.image_size,
                output_mime_type: input.output_mime_type,
                image_config: input.image_config,
            },
        );
    }
    if input.image.is_some() || !input.images.is_empty() || input.image_config.is_some() {
        return Err(invalid(
            "Imagen makes images from a prompt only: change an image with editImage, or use a Gemini image model",
        ));
    }
    let mut extra = Map::new();
    if let Some(ratio) = input.aspect_ratio {
        extra.insert("aspectRatio".into(), json!(ratio));
    }
    if let Some(size) = input.image_size {
        extra.insert("sampleImageSize".into(), json!(size));
    }
    if let Some(enhance) = input.enhance_prompt {
        extra.insert("enhancePrompt".into(), json!(enhance));
    }
    let options = Options {
        number_of_images: input.number_of_images,
        negative_prompt: input.negative_prompt,
        seed: input.seed,
        storage_uri: input.storage_uri,
        output_mime_type: input.output_mime_type,
        person_generation: input.person_generation,
        safety_setting: input.safety_setting,
        add_watermark: input.add_watermark,
        parameters: input.parameters,
    };
    let parameters = options.parameters(extra)?;
    predict(
        at,
        transport,
        model,
        &json!({ "prompt": input.prompt }),
        &parameters,
    )
}

// ---- editImage ----

/// How `editImage` changes the image.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EditMode {
    InpaintInsertion,
    InpaintRemoval,
    Outpaint,
    BackgroundSwap,
    ProductImage,
    Default,
}

impl EditMode {
    fn api_name(self) -> &'static str {
        match self {
            Self::InpaintInsertion => "EDIT_MODE_INPAINT_INSERTION",
            Self::InpaintRemoval => "EDIT_MODE_INPAINT_REMOVAL",
            Self::Outpaint => "EDIT_MODE_OUTPAINT",
            Self::BackgroundSwap => "EDIT_MODE_BGSWAP",
            Self::ProductImage => "EDIT_MODE_PRODUCT_IMAGE",
            Self::Default => "EDIT_MODE_DEFAULT",
        }
    }
}

/// Which part of the image the edit touches, when no mask image is given.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MaskMode {
    Background,
    Foreground,
    Semantic,
}

impl MaskMode {
    fn api_name(self) -> &'static str {
        match self {
            Self::Background => "MASK_MODE_BACKGROUND",
            Self::Foreground => "MASK_MODE_FOREGROUND",
            Self::Semantic => "MASK_MODE_SEMANTIC",
        }
    }
}

/// `editImage`'s input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EditImage {
    prompt: String,
    image: FileInput,
    model: Option<String>,
    edit_mode: Option<EditMode>,
    mask: Option<FileInput>,
    mask_mode: Option<MaskMode>,
    #[serde(default)]
    mask_classes: Vec<u32>,
    mask_dilation: Option<f64>,
    #[serde(default)]
    reference_images: Vec<Value>,
    base_steps: Option<u32>,
    number_of_images: Option<u32>,
    negative_prompt: Option<String>,
    seed: Option<i64>,
    storage_uri: Option<String>,
    output_mime_type: Option<String>,
    person_generation: Option<String>,
    safety_setting: Option<String>,
    parameters: Option<Map<String, Value>>,
}

/// Edits an image with Imagen: inpainting through a mask image or an
/// automatic one, outpainting, background swap.
pub fn edit_image(
    at: &Vertex,
    transport: &mut impl Transport,
    input: EditImage,
) -> Result<ToolResponse, Failure> {
    let model = Model::pick(input.model, DEFAULT_EDIT_MODEL)?;
    let mut references = vec![json!({
        "referenceType": "REFERENCE_TYPE_RAW",
        "referenceId": 1,
        "referenceImage": media_input(&input.image, "image")?,
    })];
    let mask_mode = match (&input.mask, input.mask_mode) {
        (Some(_), Some(_)) => return Err(invalid("give mask or maskMode, not both")),
        (Some(_), None) => Some("MASK_MODE_USER_PROVIDED"),
        (None, mode) => mode.map(MaskMode::api_name),
    };
    if mask_mode != Some("MASK_MODE_SEMANTIC") && !input.mask_classes.is_empty() {
        return Err(invalid("maskClasses go with maskMode semantic"));
    }
    if let Some(mode) = mask_mode {
        let mut config = json!({ "maskMode": mode });
        if !input.mask_classes.is_empty() {
            config["maskClasses"] = json!(input.mask_classes);
        }
        if let Some(dilation) = input.mask_dilation {
            config["dilation"] = json!(dilation);
        }
        let mut reference = json!({
            "referenceType": "REFERENCE_TYPE_MASK",
            "referenceId": 2,
            "maskImageConfig": config,
        });
        if let Some(mask) = &input.mask {
            reference["referenceImage"] = media_input(mask, "mask")?;
        }
        references.push(reference);
    } else if input.mask_dilation.is_some() {
        return Err(invalid("maskDilation goes with mask or maskMode"));
    }
    references.extend(input.reference_images);

    let mut extra = Map::new();
    if let Some(mode) = input.edit_mode {
        extra.insert("editMode".into(), json!(mode.api_name()));
    }
    if let Some(steps) = input.base_steps {
        extra.insert("editConfig".into(), json!({ "baseSteps": steps }));
    }
    let options = Options {
        number_of_images: input.number_of_images,
        negative_prompt: input.negative_prompt,
        seed: input.seed,
        storage_uri: input.storage_uri,
        output_mime_type: input.output_mime_type,
        person_generation: input.person_generation,
        safety_setting: input.safety_setting,
        add_watermark: None,
        parameters: input.parameters,
    };
    let parameters = options.parameters(extra)?;
    predict(
        at,
        transport,
        model,
        &json!({ "prompt": input.prompt, "referenceImages": references }),
        &parameters,
    )
}

// ---- upscaleImage ----

/// How much bigger `upscaleImage` makes the image.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
pub enum Factor {
    #[serde(rename = "x2")]
    X2,
    #[serde(rename = "x3")]
    X3,
    #[serde(rename = "x4")]
    X4,
}

/// `upscaleImage`'s input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct UpscaleImage {
    image: FileInput,
    factor: Factor,
    model: Option<String>,
    enhance_input_image: Option<bool>,
    image_preservation_factor: Option<f64>,
    storage_uri: Option<String>,
    output_mime_type: Option<String>,
    parameters: Option<Map<String, Value>>,
}

/// Makes an image bigger with Imagen.
pub fn upscale_image(
    at: &Vertex,
    transport: &mut impl Transport,
    input: UpscaleImage,
) -> Result<ToolResponse, Failure> {
    let model = Model::pick(input.model, DEFAULT_UPSCALE_MODEL)?;
    let mut upscale = json!({ "upscaleFactor": input.factor });
    if let Some(enhance) = input.enhance_input_image {
        upscale["enhanceInputImage"] = json!(enhance);
    }
    if let Some(factor) = input.image_preservation_factor {
        upscale["imagePreservationFactor"] = json!(factor);
    }
    let mut extra = Map::new();
    extra.insert("mode".into(), json!("upscale"));
    extra.insert("upscaleConfig".into(), upscale);
    let options = Options {
        number_of_images: Some(1),
        storage_uri: input.storage_uri,
        output_mime_type: input.output_mime_type,
        parameters: input.parameters,
        ..Options::default()
    };
    let parameters = options.parameters(extra)?;
    predict(
        at,
        transport,
        model,
        &json!({ "image": media_input(&input.image, "image")? }),
        &parameters,
    )
}
