// Draws the extension's icons (a crosshair in a rounded square, the same
// mark as the Windows app's tray icon) as PNG files. No dependencies.
import fs from 'node:fs';
import path from 'node:path';
import zlib from 'node:zlib';
import { fileURLToPath } from 'node:url';

const out = path.join(path.dirname(fileURLToPath(import.meta.url)), '..', 'extension', 'icons');

function crcTable() {
  const t = new Uint32Array(256);
  for (let n = 0; n < 256; n++) {
    let c = n;
    for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
    t[n] = c >>> 0;
  }
  return t;
}
const CRC = crcTable();
function crc32(buf) {
  let c = 0xffffffff;
  for (const b of buf) c = CRC[(c ^ b) & 0xff] ^ (c >>> 8);
  return (c ^ 0xffffffff) >>> 0;
}
function chunk(type, data) {
  const len = Buffer.alloc(4);
  len.writeUInt32BE(data.length);
  const td = Buffer.concat([Buffer.from(type, 'ascii'), data]);
  const crc = Buffer.alloc(4);
  crc.writeUInt32BE(crc32(td));
  return Buffer.concat([len, td, crc]);
}

function icon(size) {
  const s = size;
  const raw = Buffer.alloc((s * 4 + 1) * s);
  const clamp = (v) => Math.max(0, Math.min(1, v));
  for (let y = 0; y < s; y++) {
    raw[y * (s * 4 + 1)] = 0;
    for (let x = 0; x < s; x++) {
      const fx = x + 0.5, fy = y + 0.5;
      const r = s * 0.22;
      const dx = Math.abs(fx - s / 2) - (s / 2 - r - s / 32);
      const dy = Math.abs(fy - s / 2) - (s / 2 - r - s / 32);
      const outside = Math.hypot(Math.max(dx, 0), Math.max(dy, 0)) - r;
      const body = clamp(0.5 - outside);
      const lw = Math.max(1.1, s / 18);
      const d = Math.hypot(fx - s / 2, fy - s / 2);
      const ring = clamp(lw - Math.abs(d - s * 0.22));
      const ax = Math.abs(fx - s / 2), ay = Math.abs(fy - s / 2);
      const tickH = clamp(lw - ay) * (ax > s * 0.30 && ax < s * 0.42 ? 1 : 0);
      const tickV = clamp(lw - ax) * (ay > s * 0.30 && ay < s * 0.42 ? 1 : 0);
      const dot = clamp(lw * 1.3 - d);
      const white = Math.max(ring, tickH, tickV, dot);
      const mix = (b) => Math.round(b + (255 - b) * white);
      const o = y * (s * 4 + 1) + 1 + x * 4;
      raw[o] = mix(0x2f); raw[o + 1] = mix(0x6b); raw[o + 2] = mix(0xff); raw[o + 3] = Math.round(body * 255);
    }
  }
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(s, 0); ihdr.writeUInt32BE(s, 4);
  ihdr[8] = 8; ihdr[9] = 6; ihdr[10] = 0; ihdr[11] = 0; ihdr[12] = 0;
  return Buffer.concat([
    Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
    chunk('IHDR', ihdr), chunk('IDAT', zlib.deflateSync(raw, { level: 9 })), chunk('IEND', Buffer.alloc(0)),
  ]);
}

fs.mkdirSync(out, { recursive: true });
for (const size of [16, 32, 48, 128]) fs.writeFileSync(path.join(out, `icon-${size}.png`), icon(size));
console.log('extension/icons written');
