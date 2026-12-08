// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

/**
 * What an icon may hold before mesher draws it, read a second time.
 *
 * The rules are the SDK's, in `mesher-manifest`'s `icon.rs` (`check_icon`,
 * `check_data_icon`): a PNG or an SVG of at most 64 KiB, with nothing in it
 * but the picture. A PNG is walked chunk by chunk: every CRC must match, the
 * image must be 16 to 1024 pixels a side, and only the chunks that draw it
 * are allowed. An SVG must be plain XML (no DTD or entities of its own) made
 * of the elements and attributes below, with every reference (`href`,
 * `url()`) pointing at an `#id` inside the icon.
 *
 * The SDK checks a manifest's icons when a connector builds, and a host
 * checks every icon again before keeping it; this module lets the catalog
 * leave out, with a reason its author can read, an icon a host would drop.
 * When `icon.rs` changes, this changes with it.
 */

import { crc32 } from 'node:zlib'

/** The most bytes an icon may have, decoded. */
export const ICON_MAX_BYTES = 64 * 1024
/** The fewest pixels a side of a PNG icon may have. */
export const ICON_MIN_SIDE = 16
/** The most pixels a side of a PNG icon may have. */
export const ICON_MAX_SIDE = 1024
export const PNG_MIME_TYPE = 'image/png'
export const SVG_MIME_TYPE = 'image/svg+xml'
/** The most XML nodes an SVG icon may have. */
export const SVG_MAX_NODES = 4096

const ok = (value) => ({ ok: true, ...value })
const bad = (reason) => ({ ok: false, reason })
const tooBig = () => bad(`an icon may have at most ${ICON_MAX_BYTES / 1024} KiB`)

/** The MIME type `value` names, lowercase, without parameters. */
export function mimeEssence(value) {
  return value.split(';')[0].trim().toLowerCase()
}

/** Whether `src` is a `data:` URI. */
export function isDataUri(src) {
  return typeof src === 'string' && src.slice(0, 5).toLowerCase() === 'data:'
}

/** Decodes a `data:` URI, base64 or percent-encoded: `{ ok, mimeType, bytes }`. */
export function decodeDataUri(src) {
  if (!isDataUri(src)) return bad('not a data: URI')
  const rest = src.slice(5)
  const comma = rest.indexOf(',')
  if (comma < 0) return bad('a data: URI needs a comma before its data')
  const body = rest.slice(comma + 1)
  // Percent-encoding at most triples a byte, and base64 adds a third.
  if (body.length > ICON_MAX_BYTES * 3) return tooBig()
  const [type, ...params] = rest.slice(0, comma).split(';')
  const decoded = percentDecode(body)
  let bytes = decoded
  if (params.some((param) => param.trim().toLowerCase() === 'base64')) {
    const text = decoded.toString('latin1').replace(/[\t\n\f\r ]/g, '')
    if (!/^[A-Za-z0-9+/]*={0,2}$/.test(text) || text.replace(/=+$/, '').length % 4 === 1) {
      return bad('its base64 does not decode')
    }
    bytes = Buffer.from(text, 'base64')
  }
  if (bytes.length > ICON_MAX_BYTES) return tooBig()
  return ok({ mimeType: mimeEssence(type), bytes })
}

/** `text` with each `%XX` turned into its byte, as the `percent-encoding` crate does. */
function percentDecode(text) {
  const raw = Buffer.from(text, 'utf8')
  const out = []
  for (let i = 0; i < raw.length; i++) {
    const hex = raw[i] === 0x25 ? raw.subarray(i + 1, i + 3).toString('latin1') : ''
    if (/^[0-9a-fA-F]{2}$/.test(hex)) {
      out.push(parseInt(hex, 16))
      i += 2
    } else {
      out.push(raw[i])
    }
  }
  return Buffer.from(out)
}

/**
 * Checks that `bytes` are a safe icon of MIME type `mimeType`:
 * `{ ok, format: 'png', width, height }`, `{ ok, format: 'svg' }`, or
 * `{ ok: false, reason }`.
 */
export function checkIcon(mimeType, bytes) {
  if (bytes.length > ICON_MAX_BYTES) return tooBig()
  const essence = mimeEssence(mimeType)
  if (essence === PNG_MIME_TYPE) return checkPng(bytes)
  if (essence === SVG_MIME_TYPE) return checkSvg(bytes)
  return bad(`an icon must be ${PNG_MIME_TYPE} or ${SVG_MIME_TYPE}, not ${JSON.stringify(essence)}`)
}

/**
 * Decodes the `data:` URI `src` and checks it with {@link checkIcon}. When
 * the icon also declares a `mimeType`, it must be the URI's.
 */
export function checkDataIcon(src, declared) {
  const uri = decodeDataUri(src)
  if (!uri.ok) return uri
  if (typeof declared === 'string' && mimeEssence(declared) !== uri.mimeType) {
    return bad(`mimeType ${JSON.stringify(mimeEssence(declared))} is not the data: URI's ${JSON.stringify(uri.mimeType)}`)
  }
  return checkIcon(uri.mimeType, uri.bytes)
}

const PNG_SIGNATURE = Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a])
/** Ancillary chunks that only say how to draw the pixels. */
const DRAWING_CHUNKS = new Set(['tRNS', 'gAMA', 'cHRM', 'sRGB', 'pHYs', 'bKGD', 'sBIT'])
/** The bit depths each PNG colour type allows. */
const DEPTHS = new Map([[0, [1, 2, 4, 8, 16]], [3, [1, 2, 4, 8]], [2, [8, 16]], [4, [8, 16]], [6, [8, 16]]])

function checkPng(bytes) {
  if (bytes.length < 8 || !bytes.subarray(0, 8).equals(PNG_SIGNATURE)) return bad('not a PNG: its signature is wrong')
  let at = 8
  let width = 0
  let height = 0
  let pixels = false
  for (let first = true; ; first = false) {
    if (bytes.length - at < 8) return bad('a PNG chunk is cut short')
    const len = bytes.readUInt32BE(at)
    const kind = bytes.subarray(at + 4, at + 8)
    const name = kind.toString('latin1')
    if (bytes.length - at - 8 < len + 4) return bad('a PNG chunk is cut short')
    const data = bytes.subarray(at + 8, at + 8 + len)
    if (crc32(data, crc32(kind)) !== bytes.readUInt32BE(at + 8 + len)) return bad(`the PNG chunk ${name} has a wrong CRC`)
    at += len + 12
    if (first) {
      if (name !== 'IHDR') return bad('a PNG must start with its IHDR chunk')
      const header = pngHeader(data)
      if (!header.ok) return header
      ;({ width, height } = header)
    } else if (name === 'IDAT') {
      pixels = true
    } else if (name === 'IEND') {
      if (at !== bytes.length) return bad('a PNG may hold nothing after IEND')
      if (!pixels) return bad('a PNG needs an IDAT chunk')
      return ok({ format: 'png', width, height })
    } else if (!(DRAWING_CHUNKS.has(name) || (name === 'PLTE' && len % 3 === 0 && len <= 768))) {
      return bad(`a PNG icon may not hold a ${name} chunk (strip it, e.g. oxipng --strip all)`)
    }
  }
}

/** The width and height an `IHDR` chunk gives, once its fields check. */
function pngHeader(data) {
  const malformed = bad('the PNG IHDR chunk is malformed')
  if (data.length !== 13) return malformed
  const [depth, color, compression, filter, interlace] = data.subarray(8)
  if (!(DEPTHS.get(color) ?? []).includes(depth) || compression !== 0 || filter !== 0 || interlace > 1) return malformed
  const width = data.readUInt32BE(0)
  const height = data.readUInt32BE(4)
  const side = (n) => n >= ICON_MIN_SIDE && n <= ICON_MAX_SIDE
  if (!side(width) || !side(height)) {
    return bad(`a PNG icon must be ${ICON_MIN_SIDE} to ${ICON_MAX_SIDE} pixels a side, not ${width}x${height}`)
  }
  return ok({ width, height })
}

const SVG_NS = 'http://www.w3.org/2000/svg'
const XLINK_NS = 'http://www.w3.org/1999/xlink'
const XML_NS = 'http://www.w3.org/XML/1998/namespace'

/** The elements an icon may use. */
export const SVG_ELEMENTS = new Set([
  'circle', 'clipPath', 'defs', 'desc', 'ellipse', 'g', 'line', 'linearGradient', 'mask', 'path', 'polygon',
  'polyline', 'radialGradient', 'rect', 'stop', 'svg', 'symbol', 'text', 'title', 'tspan', 'use',
])

/** The elements that may hold text. */
const TEXT_ELEMENTS = new Set(['desc', 'text', 'title', 'tspan'])

/** The attributes (without a namespace) an icon may use. */
export const SVG_ATTRIBUTES = new Set([
  'aria-hidden', 'aria-label', 'baseProfile', 'class', 'clip-path', 'clip-rule', 'clipPathUnits', 'color', 'cx',
  'cy', 'd', 'display', 'dominant-baseline', 'dx', 'dy', 'fill', 'fill-opacity', 'fill-rule', 'focusable',
  'font-family', 'font-size', 'font-style', 'font-weight', 'fr', 'fx', 'fy', 'gradientTransform', 'gradientUnits',
  'height', 'href', 'id', 'letter-spacing', 'mask', 'maskContentUnits', 'maskUnits', 'offset', 'opacity',
  'overflow', 'paint-order', 'pathLength', 'points', 'preserveAspectRatio', 'r', 'role', 'rx', 'ry',
  'shape-rendering', 'spreadMethod', 'stop-color', 'stop-opacity', 'stroke', 'stroke-dasharray',
  'stroke-dashoffset', 'stroke-linecap', 'stroke-linejoin', 'stroke-miterlimit', 'stroke-opacity', 'stroke-width',
  'style', 'text-anchor', 'text-rendering', 'transform', 'vector-effect', 'version', 'viewBox', 'visibility',
  'width', 'x', 'x1', 'x2', 'y', 'y1', 'y2',
])

const NAME = '[A-Za-z_][A-Za-z0-9_.-]*(?::[A-Za-z_][A-Za-z0-9_.-]*)?'
const TOKEN = new RegExp(
  '<!--([\\s\\S]*?)-->|<!\\[CDATA\\[([\\s\\S]*?)\\]\\]>|<\\?([\\s\\S]*?)\\?>|<!|' +
    `</(${NAME})\\s*>|<(${NAME})((?:\\s+${NAME}\\s*=\\s*(?:"[^"<]*"|'[^'<]*'))*)\\s*(/?)>|<`,
  'g',
)
const ATTRIBUTE = new RegExp(`(${NAME})\\s*=\\s*(?:"([^"]*)"|'([^']*)')`, 'g')
const NAMED_ENTITIES = { lt: '<', gt: '>', amp: '&', apos: "'", quot: '"' }

/** `text` with its character and entity references replaced; null if one is unknown. */
function unescapeXml(text) {
  let unknown = false
  const value = text.replace(/&([^;&\s]*);?/g, (whole, ref) => {
    const code = /^#x[0-9a-fA-F]+$/.test(ref) ? parseInt(ref.slice(2), 16) : /^#[0-9]+$/.test(ref) ? Number(ref.slice(1)) : -1
    if (whole.endsWith(';') && code >= 0 && code <= 0x10ffff) return String.fromCodePoint(code)
    if (whole.endsWith(';') && ref in NAMED_ENTITIES) return NAMED_ENTITIES[ref]
    unknown = true
    return ''
  })
  return unknown ? null : value
}

function checkSvg(bytes) {
  let text
  try {
    text = new TextDecoder('utf-8', { fatal: true }).decode(bytes)
  } catch {
    return bad('an SVG icon must be UTF-8')
  }
  const plain = (why) => bad(`not a plain XML SVG: ${why}`)
  // Each open element: its name and the namespaces in scope inside it.
  const stack = []
  let nodes = 0
  let root = false
  let last = 0
  const textNode = (raw) => {
    const value = unescapeXml(raw)
    if (value === null) return plain('it uses an entity XML does not define')
    if (value.trim() === '') return null
    if (stack.length === 0) return plain('text outside its root element')
    nodes++
    return TEXT_ELEMENTS.has(stack.at(-1).name) ? null : bad('an SVG icon may hold text only in <text>, <tspan>, <title> or <desc>')
  }
  const body = text.replace(/^\uFEFF/, '')
  for (const match of body.matchAll(TOKEN)) {
    const [whole, comment, cdata, pi, close, open, attributes, selfClosing] = match
    const between = textNode(body.slice(last, match.index))
    if (between) return between
    last = match.index + whole.length
    if (comment !== undefined) {
      nodes++
    } else if (cdata !== undefined) {
      if (cdata.trim() !== '') {
        if (stack.length === 0) return plain('text outside its root element')
        if (!TEXT_ELEMENTS.has(stack.at(-1).name)) return bad('an SVG icon may hold text only in <text>, <tspan>, <title> or <desc>')
      }
    } else if (pi !== undefined) {
      if (match.index === 0 && /^xml\s/.test(pi)) continue
      return bad('an SVG icon may not hold processing instructions')
    } else if (close !== undefined) {
      if (stack.at(-1)?.qname !== close) return plain(`</${close}> closes nothing open`)
      stack.pop()
    } else if (open !== undefined) {
      if (root && stack.length === 0) return plain('it has more than one root element')
      const opened = element(open, attributes, stack.at(-1)?.scope ?? { '': null, xml: XML_NS })
      if (!opened.ok) return opened
      if (!root && (opened.name !== 'svg' || opened.namespace !== SVG_NS)) {
        return bad(`an SVG icon's root must be <svg xmlns="${SVG_NS}">`)
      }
      root = true
      nodes++
      if (selfClosing !== '/') stack.push(opened)
    } else {
      return whole === '<!' ? plain('a DTD or declaration is not allowed') : plain('a "<" that starts no tag')
    }
    if (nodes > SVG_MAX_NODES) return plain(`it has more than ${SVG_MAX_NODES} nodes`)
  }
  const tail = textNode(body.slice(last))
  if (tail) return tail
  if (!root) return plain('it has no root element')
  if (stack.length > 0) return plain(`<${stack.at(-1).qname}> is never closed`)
  return ok({ format: 'svg' })
}

/** An opened element, checked: `{ ok, qname, name, namespace, scope }`. */
function element(qname, source, outer) {
  const attributes = [...source.matchAll(ATTRIBUTE)].map(([, name, double, single]) => ({ name, raw: double ?? single }))
  const scope = { ...outer }
  const seen = new Set()
  for (const { name, raw } of attributes) {
    if (seen.has(name)) return bad(`not a plain XML SVG: <${qname}> sets ${name} twice`)
    seen.add(name)
    const value = unescapeXml(raw)
    if (value === null) return bad('not a plain XML SVG: it uses an entity XML does not define')
    if (name === 'xmlns') scope[''] = value === '' ? null : value
    else if (name.startsWith('xmlns:')) scope[name.slice(6)] = value
  }
  const [prefix, local] = qname.includes(':') ? qname.split(':') : ['', qname]
  if (prefix !== '' && !(prefix in scope)) return bad(`not a plain XML SVG: the prefix ${prefix} is not declared`)
  const namespace = scope[prefix]
  if (namespace !== SVG_NS || !SVG_ELEMENTS.has(local)) return bad(`an SVG icon may not use <${local}>`)
  for (const { name, raw } of attributes) {
    if (name === 'xmlns' || name.startsWith('xmlns:')) continue
    const [aprefix, alocal] = name.includes(':') ? name.split(':') : ['', name]
    if (aprefix !== '' && !(aprefix in scope)) return bad(`not a plain XML SVG: the prefix ${aprefix} is not declared`)
    const allowed = aprefix === '' ? SVG_ATTRIBUTES.has(alocal) : scope[aprefix] === XLINK_NS && alocal === 'href'
    if (!allowed) return bad(`an SVG icon may not use the attribute ${alocal} (on <${local}>)`)
    const checked = attributeValue(alocal, unescapeXml(raw))
    if (!checked.ok) return checked
  }
  return ok({ qname, name: local, namespace, scope })
}

/** Checks that an attribute value points nowhere outside the icon. */
function attributeValue(name, value) {
  if (name === 'href') {
    return /^#[A-Za-z0-9_.:-]+$/.test(value.trim()) ? ok() : bad('an SVG icon\'s href must point to an #id inside it')
  }
  const squeezed = value.replace(/\s/g, '').toLowerCase()
  const banned = ['javascript:', 'data:', '@import', 'expression(', '\\'].find((word) => squeezed.includes(word))
  if (banned) return bad(`an SVG icon's ${name} may not contain ${JSON.stringify(banned)}`)
  for (const [, target] of squeezed.matchAll(/url\(['"]*(.?)/g)) {
    if (target !== '#') return bad(`an SVG icon's ${name} may use url() only for an #id inside it`)
  }
  return ok()
}
