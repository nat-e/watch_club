// Lays out the views made of rows, the data model: the domains side by side, each with its tables
// stacked, and each table with its columns as rows, in the order of the model.
// docs/architecture/customization.tsx draws the rows.

const ROW = {width: 440, padding: {x: 12, y: 6}, gap: 3, codeLineHeight: 18};
const DOC = {charWidth: 6.4, lineHeight: 16};
const FRAME = {padding: 14, title: 44, gap: 12, docGap: 6};
const TOP_FRAMES_GAP = 80;
const ARROWHEAD = 10;

/**
 * Whether the view has rows, which `layOutRows` lays out.
 *
 * @param view A view as LikeC4 lays it out
 */
export function hasRows(view) {
  return view.nodes.some(node => isRow(node));
}

/**
 * Returns the view with its rows and frames placed, and its arrows drawn between them.
 *
 * @param view A view as LikeC4 lays it out
 * @param model The LikeC4 model of the view's elements
 */
export function layOutRows(view, model) {
  view = structuredClone(view);
  const childrenOf = parent =>
    sortByModel(
      view.nodes.filter(node => node.parent === parent),
      model,
    );
  const docOf = id => model.findElement(id)?.getMetadata('doc');

  // The frames at the top side by side, each one's children stacked inside it
  let x = 0;
  for (const frame of childrenOf(null)) {
    place(frame, x, 0, childrenOf, docOf);
    x += frame.width + TOP_FRAMES_GAP;
  }

  // Arrows within a frame run beside it, each in its own lane
  const byId = new Map(view.nodes.map(node => [node.id, node]));
  const topFrameOf = node => (node.parent ? topFrameOf(byId.get(node.parent)) : node);
  const lanesTaken = new Map();
  for (const edge of view.edges) {
    const [source, target] = [byId.get(edge.source), byId.get(edge.target)];
    const frame = topFrameOf(source);
    const lane = lanesTaken.get(frame) ?? 0;
    lanesTaken.set(frame, lane + 1);
    edge.points = route(source, target, frame, topFrameOf(target), lane);
    edge.controlPoints = null;
    edge.labelBBox = null;
  }

  view.bounds = boundsOf(view);
  return view;
}

function isRow(node) {
  return node.kind === 'column';
}

/**
 * Returns the sibling nodes in the order their model lists them, or as the view lists them when
 * they aren't elements, such as groups.
 */
function sortByModel(nodes, model) {
  const parent = nodes.length > 0 ? model.findElement(nodes[0].id)?.parent : null;
  if (!parent) {
    return nodes;
  }
  const order = [...parent.children()].map(child => child.id);
  return nodes.toSorted((a, b) => order.indexOf(a.id) - order.indexOf(b.id));
}

/** Places the node with its top left corner at (x, y), its children stacked inside it. */
function place(node, x, y, childrenOf, docOf) {
  if (isRow(node)) {
    Object.assign(node, {x, y, width: ROW.width, height: rowHeight(docOf(node.id))});
    return;
  }

  const children = childrenOf(node.id);
  const doc = docOf(node.id);
  let cursor = y + FRAME.title;
  if (doc) {
    cursor += lineCount(doc) * DOC.lineHeight + FRAME.docGap;
  }
  let width = 0;
  children.forEach((child, index) => {
    // A table's rows touch; tables are set apart
    if (index > 0 && !isRow(child)) {
      cursor += FRAME.gap;
    }
    place(child, x + FRAME.padding, cursor, childrenOf, docOf);
    cursor += child.height;
    width = Math.max(width, child.width);
  });

  // A frame is as wide as its widest child, so the rows of a frame line up
  for (const child of children) {
    stretch(child, width, childrenOf);
  }
  Object.assign(node, {x, y, width: width + 2 * FRAME.padding, height: cursor + FRAME.padding - y});
}

/** Widens the node and its descendants so that the node is `width` wide. */
function stretch(node, width, childrenOf) {
  const growth = width - node.width;
  if (growth <= 0) {
    return;
  }
  node.width = width;
  for (const child of childrenOf(node.id)) {
    stretch(child, child.width + growth, childrenOf);
  }
}

/** Returns the height of a row: its name and type, then one line of its doc. */
function rowHeight(doc) {
  return 2 * ROW.padding.y + ROW.codeLineHeight + (doc ? ROW.gap + DOC.lineHeight : 0);
}

/** Returns the lines a table's doc takes, in a frame as wide as its rows. */
function lineCount(text) {
  const charsPerLine = Math.floor((ROW.width - 2 * ROW.padding.x) / DOC.charWidth);
  return Math.ceil(text.length / charsPerLine);
}

/**
 * Returns the points of an arrow between two rows: in a lane beside their frame when it's the same,
 * else from the side of one frame to the side of the other.
 */
function route(source, target, sourceFrame, targetFrame, lane) {
  const sourceMiddle = source.y + source.height / 2;
  const targetMiddle = target.y + target.height / 2;
  if (sourceFrame === targetFrame) {
    const laneX = sourceFrame.x + sourceFrame.width + 16 + lane * 12;
    return [
      [source.x + source.width, sourceMiddle],
      [laneX, sourceMiddle],
      [laneX, targetMiddle],
      [target.x + target.width + ARROWHEAD, targetMiddle],
    ];
  }
  const toTheRight = sourceFrame.x < targetFrame.x;
  const start = toTheRight ? source.x + source.width : source.x;
  const end = toTheRight ? target.x - ARROWHEAD : target.x + target.width + ARROWHEAD;
  const middle = toTheRight
    ? sourceFrame.x + sourceFrame.width + TOP_FRAMES_GAP / 2
    : sourceFrame.x - TOP_FRAMES_GAP / 2;
  return [
    [start, sourceMiddle],
    [middle, sourceMiddle],
    [middle, targetMiddle],
    [end, targetMiddle],
  ];
}

function boundsOf(view) {
  const points = view.edges.flatMap(edge => edge.points);
  const right = Math.max(...view.nodes.map(node => node.x + node.width), ...points.map(([x]) => x));
  const bottom = Math.max(...view.nodes.map(node => node.y + node.height));
  return {x: -20, y: -20, width: right + 40, height: bottom + 40};
}
