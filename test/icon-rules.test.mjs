// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

/**
 * Tests for scripts/icon-rules.mjs: the catalog's copy of the SDK's icon
 * check (`mesher-manifest`'s `icon.rs`). Each case here is one that check
 * keeps or refuses, with its reason.
 */

import assert from 'node:assert/strict'
import test from 'node:test'
import { crc32 } from 'node:zlib'

import {
  ICON_MAX_BYTES,
  SVG_ATTRIBUTES,
  SVG_ELEMENTS,
  SVG_MAX_NODES,
  checkDataIcon,
  checkIcon,
  decodeDataUri,
  isDataUri,
  mimeEssence,
} from '../scripts/icon-rules.mjs'

const SIGNATURE = Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a])

/** A PNG chunk of type `kind` holding `data`, with its CRC. */
function chunk(kind, data = Buffer.alloc(0)) {
  const head = Buffer.alloc(8)
  head.writeUInt32BE(data.length, 0)
  head.write(kind, 4, 'latin1')
  const crc = Buffer.alloc(4)
  crc.writeUInt32BE(crc32(data, crc32(head.subarray(4))))
  return Buffer.concat([head, data, crc])
}

/** An IHDR chunk's data. */
function ihdr({ width = 16, height = 16, depth = 8, color = 6, compression = 0, filter = 0, interlace = 0 } = {}) {
  const data = Buffer.alloc(13)
  data.writeUInt32BE(width, 0)
  data.writeUInt32BE(height, 4)
  data.set([depth, color, compression, filter, interlace], 8)
  return data
}

/** A PNG made of `chunks` after its signature. */
const png = (...chunks) => Buffer.concat([SIGNATURE, ...chunks])
const good = () => png(chunk('IHDR', ihdr()), chunk('IDAT', Buffer.from([0])), chunk('IEND'))
const svg = (text) => Buffer.from(text, 'utf8')
const SVG_OPEN = '<svg xmlns="http://www.w3.org/2000/svg">'
const inSvg = (inner) => svg(`${SVG_OPEN}${inner}</svg>`)
const reason = (result) => (result.ok ? 'ok' : result.reason)

test('the allowlists are the SDK\'s', () => {
  assert.equal(SVG_ELEMENTS.size, 21)
  assert.equal(SVG_ATTRIBUTES.size, 73)
})

test('a data: URI decodes, base64 or percent-encoded', () => {
  assert.equal(isDataUri('DATA:x'), true)
  assert.equal(isDataUri('https://x'), false)
  assert.equal(isDataUri(1), false)
  assert.equal(mimeEssence(' Image/SVG+XML; charset=utf-8'), 'image/svg+xml')
  assert.deepEqual(decodeDataUri('data:image/svg+xml;base64,PHN2Zy8+'), { ok: true, mimeType: 'image/svg+xml', bytes: Buffer.from('<svg/>') })
  assert.deepEqual(decodeDataUri('data:image/svg+xml;base64,PHN2Zy8'), { ok: true, mimeType: 'image/svg+xml', bytes: Buffer.from('<svg/') })
  assert.deepEqual(decodeDataUri('data:image/svg+xml; BASE64 ,PHN2\n Zy8+').bytes, Buffer.from('<svg/>'))
  assert.deepEqual(decodeDataUri('data:image/svg+xml;base64,PHN2%5A%79%38%2B').bytes, Buffer.from('<svg/>'))
  assert.deepEqual(decodeDataUri('data:image/svg+xml,%3Csvg%2F%3E%zz%4').bytes, Buffer.from('<svg/>%zz%4'))
  assert.equal(reason(decodeDataUri('https://x.test/i.png')), 'not a data: URI')
  assert.equal(reason(decodeDataUri('data:image/png;base64')), 'a data: URI needs a comma before its data')
  assert.equal(reason(decodeDataUri('data:image/png;base64,***')), 'its base64 does not decode')
  assert.equal(reason(decodeDataUri('data:image/png;base64,AAAAA')), 'its base64 does not decode')
  assert.equal(reason(decodeDataUri(`data:image/png,${'a'.repeat(ICON_MAX_BYTES * 3 + 1)}`)), 'an icon may have at most 64 KiB')
  assert.equal(reason(decodeDataUri(`data:image/png,${'a'.repeat(ICON_MAX_BYTES + 1)}`)), 'an icon may have at most 64 KiB')
})

test('a data: icon must be the type it declares', () => {
  const uri = `data:image/png;base64,${good().toString('base64')}`
  assert.deepEqual(checkDataIcon(uri), { ok: true, format: 'png', width: 16, height: 16 })
  assert.deepEqual(checkDataIcon(uri, 'Image/PNG'), { ok: true, format: 'png', width: 16, height: 16 })
  assert.equal(reason(checkDataIcon(uri, 'image/svg+xml')), 'mimeType "image/svg+xml" is not the data: URI\'s "image/png"')
  assert.equal(reason(checkDataIcon('nope')), 'not a data: URI')
})

test('an icon is a PNG or an SVG of at most 64 KiB', () => {
  assert.equal(reason(checkIcon('image/gif', Buffer.from('GIF89a'))), 'an icon must be image/png or image/svg+xml, not "image/gif"')
  assert.equal(reason(checkIcon('image/png', Buffer.alloc(ICON_MAX_BYTES + 1))), 'an icon may have at most 64 KiB')
})

test('a PNG is walked chunk by chunk', () => {
  assert.deepEqual(checkIcon('image/png', good()), { ok: true, format: 'png', width: 16, height: 16 })
  const drawing = png(
    chunk('IHDR', ihdr({ width: 1024, height: 16, color: 3, depth: 1, interlace: 1 })),
    chunk('PLTE', Buffer.alloc(768)),
    ...['tRNS', 'gAMA', 'cHRM', 'sRGB', 'pHYs', 'bKGD', 'sBIT'].map((kind) => chunk(kind, Buffer.from([1]))),
    chunk('IDAT'),
    chunk('IEND'),
  )
  assert.deepEqual(checkIcon('image/png', drawing), { ok: true, format: 'png', width: 1024, height: 16 })

  const cases = [
    [Buffer.from('GIF89a'), 'not a PNG: its signature is wrong'],
    [Buffer.from('\x89PNG'), 'not a PNG: its signature is wrong'],
    [png(), 'a PNG chunk is cut short'],
    [png(chunk('IHDR', ihdr()).subarray(0, 20)), 'a PNG chunk is cut short'],
    [png(Buffer.from([0xff, 0xff, 0xff, 0xff, 0x49, 0x48, 0x44, 0x52])), 'a PNG chunk is cut short'],
    [png(Buffer.concat([chunk('IHDR', ihdr()).subarray(0, 21), Buffer.from([0, 0, 0, 0])])), 'the PNG chunk IHDR has a wrong CRC'],
    [png(chunk('IDAT'), chunk('IEND')), 'a PNG must start with its IHDR chunk'],
    [png(chunk('IHDR', ihdr().subarray(0, 12))), 'the PNG IHDR chunk is malformed'],
    [png(chunk('IHDR', ihdr({ color: 3, depth: 16 }))), 'the PNG IHDR chunk is malformed'],
    [png(chunk('IHDR', ihdr({ color: 5 }))), 'the PNG IHDR chunk is malformed'],
    [png(chunk('IHDR', ihdr({ compression: 1 }))), 'the PNG IHDR chunk is malformed'],
    [png(chunk('IHDR', ihdr({ filter: 1 }))), 'the PNG IHDR chunk is malformed'],
    [png(chunk('IHDR', ihdr({ interlace: 2 }))), 'the PNG IHDR chunk is malformed'],
    [png(chunk('IHDR', ihdr({ width: 15 }))), 'a PNG icon must be 16 to 1024 pixels a side, not 15x16'],
    [png(chunk('IHDR', ihdr({ height: 1025 }))), 'a PNG icon must be 16 to 1024 pixels a side, not 16x1025'],
    [png(chunk('IHDR', ihdr()), chunk('IDAT'), chunk('IEND'), Buffer.from([0])), 'a PNG may hold nothing after IEND'],
    [png(chunk('IHDR', ihdr()), chunk('IEND')), 'a PNG needs an IDAT chunk'],
    [png(chunk('IHDR', ihdr()), chunk('tEXt', Buffer.from('a\0b')), chunk('IDAT'), chunk('IEND')), 'a PNG icon may not hold a tEXt chunk (strip it, e.g. oxipng --strip all)'],
    [png(chunk('IHDR', ihdr()), chunk('PLTE', Buffer.alloc(4)), chunk('IEND')), 'a PNG icon may not hold a PLTE chunk (strip it, e.g. oxipng --strip all)'],
    [png(chunk('IHDR', ihdr()), chunk('PLTE', Buffer.alloc(771)), chunk('IEND')), 'a PNG icon may not hold a PLTE chunk (strip it, e.g. oxipng --strip all)'],
    [png(chunk('IHDR', ihdr()), chunk('IDAT')), 'a PNG chunk is cut short'],
  ]
  for (const [bytes, expected] of cases) assert.equal(reason(checkIcon('image/png', bytes)), expected, expected)
})

test('an SVG is plain XML made of shapes', () => {
  const kept = [
    '<?xml version="1.0" encoding="UTF-8"?>\n<!-- logo --><svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="M0 0h24v24H0z"/></svg>\n',
    '﻿<svg xmlns="http://www.w3.org/2000/svg"/>',
    `${SVG_OPEN}<title>A &amp; B &#65;&#x42;</title><text>x<tspan>y</tspan></text><desc><![CDATA[ a < b ]]></desc></svg>`,
    `${SVG_OPEN}<defs><linearGradient id="g"><stop offset="0"/></linearGradient></defs><rect fill="url(#g)" style="fill: url( '#g' )"/></svg>`,
    '<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink"><use xlink:href="#a"/><use href=" #b.c:d-e_f "/></svg>',
    '<s:svg xmlns:s="http://www.w3.org/2000/svg"><s:g><![CDATA[  ]]></s:g></s:svg>',
    `${SVG_OPEN}<g xmlns="http://www.w3.org/2000/svg"/></svg>`,
    `<svg xmlns='http://www.w3.org/2000/svg' width = '1'></svg >`,
  ]
  for (const text of kept) assert.deepEqual(checkIcon('image/svg+xml', svg(text)), { ok: true, format: 'svg' }, text)
})

test('an SVG with anything but the picture is refused', () => {
  const plain = (why) => `not a plain XML SVG: ${why}`
  const cases = [
    [Buffer.from([0x3c, 0xff]), 'an SVG icon must be UTF-8'],
    ['', plain('it has no root element')],
    ['<!DOCTYPE svg [<!ENTITY x "y">]><svg xmlns="http://www.w3.org/2000/svg"/>', plain('a DTD or declaration is not allowed')],
    [`${SVG_OPEN}<g></svg>`, plain('</svg> closes nothing open')],
    [`${SVG_OPEN}<g/>`, plain('<svg> is never closed')],
    [`${SVG_OPEN}</svg><svg/>`, plain('it has more than one root element')],
    [`${SVG_OPEN}<title> a < b</title></svg>`, plain('a "<" that starts no tag')],
    [`${SVG_OPEN}</svg>tail`, plain('text outside its root element')],
    [`<![CDATA[x]]>${SVG_OPEN}</svg>`, plain('text outside its root element')],
    [`${SVG_OPEN}<title>&ent;</title></svg>`, plain('it uses an entity XML does not define')],
    [`${SVG_OPEN}<title>a & b</title></svg>`, plain('it uses an entity XML does not define')],
    [`${SVG_OPEN}<title>&#x110000;</title></svg>`, plain('it uses an entity XML does not define')],
    [`${SVG_OPEN}<rect fill="&ent;"/></svg>`, plain('it uses an entity XML does not define')],
    [`${SVG_OPEN}<rect x="1" x="2"/></svg>`, plain('<rect> sets x twice')],
    ['<a:svg xmlns="http://www.w3.org/2000/svg"/>', plain('the prefix a is not declared')],
    [`${SVG_OPEN}<rect a:x="1"/></svg>`, plain('the prefix a is not declared')],
    [inSvg('<g/>'.repeat(SVG_MAX_NODES)), plain(`it has more than ${SVG_MAX_NODES} nodes`)],
    ['<svg/>', 'an SVG icon may not use <svg>'],
    ['<svg xmlns="http://example.com"/>', 'an SVG icon may not use <svg>'],
    ['<g xmlns="http://www.w3.org/2000/svg"/>', 'an SVG icon\'s root must be <svg xmlns="http://www.w3.org/2000/svg">'],
    [`${SVG_OPEN}<g xmlns=""/></svg>`, 'an SVG icon may not use <g>'],
    [inSvg('<script>alert(1)</script>'), 'an SVG icon may not use <script>'],
    [inSvg('<foreignObject/>'), 'an SVG icon may not use <foreignObject>'],
    [inSvg('<image href="#a"/>'), 'an SVG icon may not use <image>'],
    [inSvg('<style>rect{}</style>'), 'an SVG icon may not use <style>'],
    [inSvg('<?php x ?>'), 'an SVG icon may not hold processing instructions'],
    [`\n<?xml version="1.0"?>${SVG_OPEN}</svg>`, 'an SVG icon may not hold processing instructions'],
    [inSvg('hello'), 'an SVG icon may hold text only in <text>, <tspan>, <title> or <desc>'],
    [inSvg('<g><![CDATA[x]]></g>'), 'an SVG icon may hold text only in <text>, <tspan>, <title> or <desc>'],
    [inSvg('<rect onclick="x()"/>'), 'an SVG icon may not use the attribute onclick (on <rect>)'],
    [inSvg('<g xml:space="preserve"/>'), 'an SVG icon may not use the attribute space (on <g>)'],
    ['<svg xmlns="http://www.w3.org/2000/svg" xmlns:e="http://example.com"><rect e:href="#a"/></svg>', 'an SVG icon may not use the attribute href (on <rect>)'],
    ['<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink"><use xlink:title="x"/></svg>', 'an SVG icon may not use the attribute title (on <use>)'],
    [inSvg('<use href="https://x.test/a.svg#b"/>'), 'an SVG icon\'s href must point to an #id inside it'],
    [inSvg('<use href="#"/>'), 'an SVG icon\'s href must point to an #id inside it'],
    [inSvg('<rect fill="java&#x09;script:x"/>'), 'an SVG icon\'s fill may not contain "javascript:"'],
    [inSvg('<rect fill="url(DATA:x)"/>'), 'an SVG icon\'s fill may not contain "data:"'],
    [inSvg('<rect style="@import x"/>'), 'an SVG icon\'s style may not contain "@import"'],
    [inSvg('<rect style="width: expression(1)"/>'), 'an SVG icon\'s style may not contain "expression("'],
    [inSvg('<rect style="fill: u\\72l(x)"/>'), 'an SVG icon\'s style may not contain "\\\\"'],
    [inSvg('<rect fill="url(#a) url(https://x.test/a)"/>'), 'an SVG icon\'s fill may use url() only for an #id inside it'],
    [inSvg('<rect fill="url("/>'), 'an SVG icon\'s fill may use url() only for an #id inside it'],
  ]
  for (const [text, expected] of cases) {
    assert.equal(reason(checkIcon('image/svg+xml', typeof text === 'string' ? svg(text) : text)), expected, String(text).slice(0, 80))
  }
})
