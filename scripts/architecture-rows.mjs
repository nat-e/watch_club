// Lays out the views made of rows, the data model and the code views: a table's columns, a
// struct's fields and a module's functions, each sized to its text and stacked in their frame in
// the order of the model. The frames at the top, such as the data model's domains, sit side by
// side. docs/architecture/customization.tsx draws the rows.

/** The kinds of elements that a view of rows draws as a row, when they have no children */
const ROW_KINDS = new Set(['column', 'field', 'function', 'struct', 'enum']);

const ROW = {padding: {x: 12, y: 6}, gap: 3};
const CODE = {charWidth: 7.9, lineHeight: 18, indent: 4};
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
 * @param describe Returns an element's title, metadata and the IDs of its children in order, or
 *   null for a group of the view
 */
export function layOutRows(view, describe) {
  view = structuredClone(view);
  const childrenOf = parent =>
    sortByModel(
      view.nodes.filter(node => node.parent === parent),
      parent ? describe(parent)?.children : null,
      describe,
    );

  // The frames at the top side by side, each one's children stacked inside it
  let x = 0;
  for (const frame of childrenOf(null)) {
    place(frame, x, 0, childrenOf, describe);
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
  return ROW_KINDS.has(node.kind) && node.children.length === 0;
}

/**
 * Returns the nodes in the order their model lists them, or as the view lists them when they
 * aren't elements, such as groups.
 */
function sortByModel(nodes, order, describe) {
  if (nodes.length === 0 || !describe(nodes[0].id)) {
    return nodes;
  }
  const modelOrder = order ?? describe(parentId(nodes[0].id)).children;
  return nodes.toSorted((a, b) => modelOrder.indexOf(a.id) - modelOrder.indexOf(b.id));
}

function parentId(id) {
  return id.slice(0, id.lastIndexOf('.'));
}

/** Places the node with its top left corner at (x, y), its children stacked inside it. */
function place(node, x, y, childrenOf, describe) {
  if (isRow(node)) {
    Object.assign(node, {x, y, width: rowWidth(node), height: rowHeight(node, describe)});
    return;
  }

  const children = childrenOf(node.id);
  const doc = describe(node.id)?.metadata.doc;
  let cursor = y + FRAME.title;
  if (doc) {
    cursor += lineCount(doc, DOC.charWidth, FRAME_DOC_WIDTH) * DOC.lineHeight + FRAME.docGap;
  }
  let width = 0;
  children.forEach((child, index) => {
    // Rows of one kind touch, like a table's; frames and changes of kind are set apart
    const previous = children[index - 1];
    if (previous && (!isRow(child) || !isRow(previous) || child.kind !== previous.kind)) {
      cursor += FRAME.gap;
    }
    place(child, x + FRAME.padding, cursor, childrenOf, describe);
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

// Columns are short: a name and a type. Code rows have room for a signature
const COLUMN_WIDTH = 440;
const CODE_WIDTH = 640;
const FRAME_DOC_WIDTH = CODE_WIDTH;

function rowWidth(node) {
  return node.kind === 'column' ? COLUMN_WIDTH : CODE_WIDTH;
}

/** Returns the height of the row: its code lines, then its doc lines, as the row draws them. */
function rowHeight(node, describe) {
  const {title, metadata} = describe(node.id);
  const code = [
    metadata.visibility,
    node.kind === 'function' ? 'fn' : '',
    title,
    metadata.signature,
  ]
    .concat(node.kind === 'column' ? [] : [metadata.type])
    .filter(Boolean)
    .join(' ');
  const width = rowWidth(node);
  const codeLines =
    node.kind === 'column' ? 1 : lineCount(code, CODE.charWidth, width, CODE.indent);
  // Fields and columns show one line of their doc, other rows two
  const maxDocLines = node.kind === 'field' || node.kind === 'column' ? 1 : 2;
  const docLines = metadata.doc
    ? Math.min(lineCount(metadata.doc, DOC.charWidth, width), maxDocLines)
    : 0;
  return (
    2 * ROW.padding.y +
    codeLines * CODE.lineHeight +
    (docLines ? ROW.gap + docLines * DOC.lineHeight : 0)
  );
}

/** Returns the lines a text takes in a row `width` wide, its next lines indented by `indent`. */
function lineCount(text, charWidth, width, indent = 0) {
  const firstLine = Math.floor((width - 2 * ROW.padding.x) / charWidth);
  const nextLines = firstLine - indent;
  return text.length <= firstLine ? 1 : 1 + Math.ceil((text.length - firstLine) / nextLines);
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
