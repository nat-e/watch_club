// Makes the logo's files that browsers, iOS and Android need, from packages/core/src/logo.svg. Git
// tracks them, so that builds don't have to draw them.
// Usage: pnpm logo
import {mkdirSync, readFileSync, writeFileSync} from 'node:fs';
import path from 'node:path';
import sharp from 'sharp';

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
const icon = drawIcon(FRAMES.icon, PATHS);
const layer = drawIcon(FRAMES.layer, PATHS);
const monochromeLayer = drawIcon(FRAMES.layer, whitenPaths(PATHS));

writeRepositoryFile('apps/web/public/favicon.svg', favicon);
writeRepositoryFile('apps/web/public/favicon.ico', await buildIco(favicon, [16, 32, 48]));
writeRepositoryFile('apps/web/public/apple-touch-icon.png', await renderOpaquePng(icon, 180));

writeRepositoryFile('apps/mobile/assets/icon.png', await renderOpaquePng(icon, 1024));
writeRepositoryFile('apps/mobile/assets/icon-foreground.png', await renderPng(layer, 1152));
writeRepositoryFile(
  'apps/mobile/assets/icon-monochrome.png',
  await renderPng(monochromeLayer, 1152),
);

/** Returns an SVG image of a square of the logo's drawing. */
function drawIcon(frame, content) {
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="${frame}">\n  ${content}\n</svg>\n`;
}

/**
 * Returns the logo in white, with its middle part half transparent, as Android replaces the colors of
 * themed icons and only keeps their opacity.
 */
function whitenPaths(paths) {
  // In the order of the paths. The mask turns white into opaque and grey into half transparent
  const maskColors = ['white', 'white', '#808080'];
  const mask = paths.replace(/fill="[^"]*"/g, () => `fill="${maskColors.shift()}"`);
  return `<mask id="logo">${mask}</mask>
  <rect width="100%" height="100%" fill="white" mask="url(#logo)"/>`;
}

/** Returns the square SVG image as a transparent PNG file, `size` pixels wide. */
function renderPng(svg, size) {
  return sharp(resizeSvg(svg, size)).png().toBuffer();
}

/** Returns the square SVG image as a PNG file on the app's background, `size` pixels wide. */
function renderOpaquePng(svg, size) {
  return sharp(resizeSvg(svg, size)).flatten({background: BACKGROUND}).png().toBuffer();
}

/**
 * Returns the square SVG image with its size in pixels, so that it's drawn at this size. Shrinking a
 * larger image would blur its edges.
 */
function resizeSvg(svg, size) {
  return Buffer.from(svg.replace('<svg ', `<svg width="${size}" height="${size}" `));
}

/** Returns an ICO file, which holds the square SVG image as a PNG file of each size. */
async function buildIco(svg, sizes) {
  const images = await Promise.all(
    sizes.map(async size => ({size, png: await renderPng(svg, size)})),
  );

  const headerSize = 6;
  const entrySize = 16;
  const header = Buffer.alloc(headerSize + entrySize * images.length);
  header.writeUInt16LE(1, 2); // An icon, rather than a cursor
  header.writeUInt16LE(images.length, 4);

  let imageOffset = header.length;
  for (const [index, {size, png}] of images.entries()) {
    const entry = headerSize + entrySize * index;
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
function writeRepositoryFile(file, content) {
  const target = path.join(REPOSITORY, file);
  mkdirSync(path.dirname(target), {recursive: true});
  writeFileSync(target, content);
  console.log(file);
}
