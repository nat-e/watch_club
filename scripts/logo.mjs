// Makes the logo's files that browsers, iOS and Android need, from packages/core/src/logo.svg. Git
// tracks them, so that builds don't have to draw them.
// Usage: pnpm logo
import {mkdirSync, readFileSync, writeFileSync} from 'node:fs';
import path from 'node:path';
import {FastResizeFilter, Transformer} from '@napi-rs/image';

const REPOSITORY = path.resolve(import.meta.dirname, '..');
const LOGO = readFileSync(path.join(REPOSITORY, 'packages/core/src/logo.svg'), 'utf8');
/** The logo's paths, without the comment and the <svg> around them */
const PATHS = LOGO.slice(LOGO.indexOf('<path'), LOGO.indexOf('</svg>')).trim();
/** The app's background, as in theme.css and app.json */
const BACKGROUND = '#120e1b';

/**
 * The squares of the logo's drawing that each kind of icon shows: the larger the square, the smaller
 * the logo in it. Their sizes put the logo's top edge, at y = 22, between two rows of pixels at each
 * size they're drawn at, so that it's sharp.
 */
const FRAMES = {
  /** As wide as the logo, for the smallest icons. The top edge is an eighth down */
  favicon: '12 12.5 76 76',
  /** The logo takes half of the height, as systems round the icon's corners */
  icon: '-6 -6 112 112',
  /**
   * Android's icons, whose edges it crops: it only promises to show the middle circle, 66 of the
   * image's 108 units wide. The splash screen shows the same image, larger
   */
  layer: '-50.8 -50.8 201.6 201.6',
};

const favicon = drawIcon(FRAMES.favicon, PATHS);
const icon = drawIcon(
  FRAMES.icon,
  `<rect x="-6" y="-6" width="112" height="112" fill="${BACKGROUND}"/>${PATHS}`,
);

write('apps/web/public/favicon.svg', favicon);
write(
  'apps/web/public/favicon.ico',
  icoFile([16, 32, 48].map(size => ({size, png: png(favicon, size)}))),
);
write('apps/web/public/apple-touch-icon.png', png(icon, 180));

write('apps/mobile/assets/icon.png', png(icon, 1024));
write('apps/mobile/assets/icon-foreground.png', png(drawIcon(FRAMES.layer, PATHS), 1152));
write(
  'apps/mobile/assets/icon-monochrome.png',
  png(drawIcon(FRAMES.layer, monochrome(PATHS)), 1152),
);

/** Returns an SVG image of a square of the logo's drawing. */
function drawIcon(frame, content) {
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="${frame}">\n  ${content}\n</svg>\n`;
}

/**
 * Returns the logo in white, with its middle part half transparent, as Android replaces the colors of
 * themed icons and only keeps their opacity.
 */
function monochrome(paths) {
  // In the order of the paths. The mask turns white into opaque and grey into half transparent
  const maskColors = ['white', 'white', '#808080'];
  const mask = paths.replace(/fill="[^"]*"/g, () => `fill="${maskColors.shift()}"`);
  return `<mask id="logo" maskUnits="userSpaceOnUse" x="12" y="22" width="76" height="56">${mask}</mask>
  <rect x="12" y="22" width="76" height="56" fill="white" mask="url(#logo)"/>`;
}

/** Returns the square SVG image as a PNG file, `size` pixels wide. */
function png(svg, size) {
  const sizedSvg = svg.replace('<svg ', `<svg width="${size}" height="${size}" `);
  return (
    Transformer.fromSvg(sizedSvg)
      // It draws small images several times larger. Averaging the pixels keeps the edges exact
      .fastResize({width: size, height: size, filter: FastResizeFilter.Box})
      .pngSync()
  );
}

/** Returns an ICO file, which holds the same image in several sizes. */
function icoFile(images) {
  const HeaderSize = 6;
  const EntrySize = 16;

  const header = Buffer.alloc(HeaderSize + EntrySize * images.length);
  header.writeUInt16LE(1, 2); // An icon, rather than a cursor
  header.writeUInt16LE(images.length, 4);

  let imageOffset = header.length;
  for (const [index, {size, png}] of images.entries()) {
    const entry = HeaderSize + EntrySize * index;
    header.writeUInt8(size, entry);
    header.writeUInt8(size, entry + 1);
    header.writeUInt16LE(1, entry + 4); // Color planes
    header.writeUInt16LE(32, entry + 6); // Bits per pixel
    header.writeUInt32LE(png.length, entry + 8);
    header.writeUInt32LE(imageOffset, entry + 12);
    imageOffset += png.length;
  }
  return Buffer.concat([header, ...images.map(image => image.png)]);
}

/** Writes a file of the repository, and its folder. */
function write(file, content) {
  const target = path.join(REPOSITORY, file);
  mkdirSync(path.dirname(target), {recursive: true});
  writeFileSync(target, content);
  console.log(file);
}
