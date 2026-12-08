// Writes the layouts that LikeC4 uses for the diagrams of docs/architecture, rather than its own:
// the System Context, Container and Component diagrams, aligned on a grid, and the data model and
// the code views, as rows. For each diff in docs/architecture/diffs, it also writes the layouts of
// the views the diff changes, `<view>@<diff>`, which compare the model before and after it. Git
// ignores them: `pnpm fix`, `pnpm check` and `pnpm c4` write them first. Give a new element of the
// grid diagrams its place here.
import {mkdirSync, rmSync, writeFileSync} from 'node:fs';
import {createRequire} from 'node:module';
import {fileURLToPath} from 'node:url';
import {LikeC4} from 'likec4';
import {hasRows, layOutRows} from './architecture-rows.mjs';

const likec4Packages = createRequire(import.meta.resolve('likec4'));
const JSON5 = likec4Packages('json5');
const {applyModelDiff} = await import(likec4Packages.resolve('@likec4/core/compute-view'));
const {LikeC4Model} = await import(likec4Packages.resolve('@likec4/core/model'));
const WIDTH = 320;
const HEIGHT = 180;
const PADDING = 42;
const PADDING_TOP = 60;
const GROUP_GAP = 200;
const ARROWHEAD = 10;

/** The diagrams laid out on a grid, by the ID of their view */
const GRID_DIAGRAMS = {index: systemContext, containers, server: serverComponents};

const model = fileURLToPath(new URL('../docs/architecture/', import.meta.url));
const layoutsFolder = `${model}.likec4`;

// Without the layouts of last time, LikeC4 computes its own, and a diff that's gone leaves none
rmSync(layoutsFolder, {recursive: true, force: true});
mkdirSync(layoutsFolder);
const likec4 = await LikeC4.fromWorkspace(model, {logger: false});
const asIs = await likec4.computedModel();
const projectId = asIs.project.id;

for (const view of Object.values((await likec4.layoutedModel()).$data.views)) {
  writeLayout(view.id, layOut(view, [asIs]));
}

// The compare views of each diff, which have the elements of the model before and after it
for (const diff of await likec4.modelDiffs.list(projectId)) {
  const after = LikeC4Model.create(applyModelDiff(asIs.$data, asIs.$data.diffs[diff.id]));
  for (const {id} of diff.views) {
    const view = await likec4.modelDiffs.layoutCompareView({
      projectId,
      diffId: diff.id,
      viewId: id,
    });
    writeLayout(`${id}@${diff.id}`, layOut(view, [after, asIs]));
  }
}
await likec4.dispose();

/**
 * Returns the view with our layout, or null for a view LikeC4 lays out itself, such as a use case.
 * `models` have the texts of its elements, the latest first.
 */
function layOut(view, models) {
  const grid = GRID_DIAGRAMS[view.id];
  if (grid) {
    return placeOnGrid(view, grid());
  }
  if (hasRows(view)) {
    return layOutRows(view, describeIn(models));
  }
  return null;
}

/**
 * Returns a function that describes an element as the first of the models that has it, with the
 * children of all of them: those the latest model adds come last, as applying a diff writes them.
 */
function describeIn(models) {
  return id => {
    const elements = models.map(model => model.findElement(id)).filter(Boolean);
    if (elements.length === 0) {
      return null;
    }
    const children = elements.toReversed().flatMap(element => [...element.children()]);
    return {
      title: elements[0].title,
      metadata: elements[0].getMetadata(),
      children: [...new Set(children.map(child => child.id))],
    };
  };
}

/** Saves the layout of a view, which LikeC4 finds by `id`, unless LikeC4 lays it out itself. */
function writeLayout(id, view) {
  if (!view) {
    return;
  }
  const layout = {...view, id, _layout: 'manual'};
  writeFileSync(`${layoutsFolder}/${id}.likec4.snap`, `${JSON5.stringify(layout, null, 2)}\n`);
}

/** The boxes of a group of external systems, in one column, or two with `second` */
function group(x, rows, first, second = []) {
  const children = {};
  first.forEach((id, row) => {
    children[id] = box(x + PADDING, rows[row]);
  });
  second.forEach((id, row) => {
    if (id) {
      children[id] = box(x + PADDING + WIDTH + 40, rows[row]);
    }
  });
  const columns = second.length ? 2 : 1;
  const width = columns * WIDTH + (columns - 1) * 40 + 2 * PADDING;
  return {children, bounds: frame(x, rows, width)};
}

function box(x, y, width = WIDTH, height = HEIGHT) {
  return {x, y, width, height};
}

/** A group's or a system's frame around rows of boxes */
function frame(x, rows, width) {
  const y = rows[0] - PADDING_TOP;
  return {x, y, width, height: rows.at(-1) + HEIGHT + PADDING - y};
}

function systemContext() {
  const rows = [160, 380, 600];
  const providers = group(-PADDING, rows, [
    'metadataProviders.tmdb',
    'metadataProviders.hardcover',
    'metadataProviders.sportarr',
  ]);
  const right = b => b.x + b.width;
  const watchclub = box(right(providers.bounds) + GROUP_GAP, rows[1]);
  const centerX = watchclub.x + WIDTH / 2;
  // The people above, side by side between the groups
  const user = box(centerX - WIDTH - 40, providers.bounds.y - 120 - HEIGHT);
  const administrator = box(centerX + 40, user.y);
  const bottom = providers.bounds.y + providers.bounds.height;
  const observability = box(centerX - 120, bottom - 135, 240, 135);
  const apps = group(right(watchclub) + GROUP_GAP, rows, [
    'automationApps.radarr',
    'automationApps.sonarr',
    'automationApps.sportarr',
  ]);
  // Below the apps, as the files they download land there
  const filesystem = box(apps.bounds.x + PADDING, bottom + 120);
  const middle = watchclub.y + HEIGHT / 2;
  const filesystemMiddle = filesystem.y + HEIGHT / 2;
  const betweenGroups = right(watchclub) + GROUP_GAP / 2;

  return {
    nodes: {
      user,
      administrator,
      watchclub,
      observability,
      filesystem,
      metadataProviders: providers.bounds,
      ...providers.children,
      automationApps: apps.bounds,
      ...apps.children,
    },
    arrows: {
      'user->watchclub': arrow(
        [user.x + WIDTH / 2, user.y + HEIGHT],
        [watchclub.x + 80, watchclub.y],
        'left',
      ),
      'administrator->watchclub': arrow(
        [administrator.x + WIDTH / 2, administrator.y + HEIGHT],
        [right(watchclub) - 80, watchclub.y],
        'right',
      ),
      'watchclub->observability': arrow(
        [centerX, watchclub.y + HEIGHT],
        [centerX, observability.y],
        'right',
      ),
      'watchclub->metadataProviders': arrow(
        [watchclub.x, middle],
        [right(providers.bounds), middle],
        'above',
      ),
      'watchclub->automationApps': arrow(
        [right(watchclub), middle],
        [apps.bounds.x, middle],
        'above',
      ),
      'watchclub->filesystem': route(
        [
          [right(watchclub), watchclub.y + HEIGHT - 40],
          [betweenGroups, watchclub.y + HEIGHT - 40],
          [betweenGroups, filesystemMiddle],
          [filesystem.x, filesystemMiddle],
        ],
        'above',
        {segment: 2},
      ),
    },
  };
}

function containers() {
  const rows = [160, 440, 720];
  const providers = group(-PADDING, rows, [
    'metadataProviders.tmdb',
    'metadataProviders.hardcover',
    'metadataProviders.sportarr',
  ]);
  const right = b => b.x + b.width;

  // WatchClub: the clients in a row, with the Chromecast receiver in the middle between the apps that
  // cast to it, the server below it, and the database below the web app
  const clientsGap = 120;
  const frameX = right(providers.bounds) + GROUP_GAP;
  const left = frameX + PADDING;
  const web = box(left, rows[0]);
  const castReceiver = box(left + WIDTH + clientsGap, rows[0]);
  const mobile = box(left + 2 * (WIDTH + clientsGap), rows[0]);
  const centerX = castReceiver.x + WIDTH / 2;
  const server = box(castReceiver.x, rows[1]);
  const database = box(left, rows[2]);
  const watchclub = frame(frameX, rows, 3 * WIDTH + 2 * clientsGap + 2 * PADDING);

  const user = box(server.x, watchclub.y - 160 - HEIGHT);
  const administrator = box(web.x, user.y);
  const bottom = watchclub.y + watchclub.height;
  const observability = box(centerX - 120, bottom + 120, 240, 135);
  const apps = group(right(watchclub) + GROUP_GAP, rows, [
    'automationApps.radarr',
    'automationApps.sonarr',
    'automationApps.sportarr',
  ]);
  // Below the apps, as the files they download land there
  const filesystem = box(apps.bounds.x + PADDING, apps.bounds.y + apps.bounds.height + 120);
  const middle = server.y + HEIGHT / 2;
  const clientsMiddle = castReceiver.y + HEIGHT / 2;
  const center = b => b.x + WIDTH / 2;
  const filesystemMiddle = filesystem.y + HEIGHT / 2;
  const betweenGroups = right(watchclub) + GROUP_GAP / 2;

  return {
    nodes: {
      user,
      administrator,
      observability,
      watchclub,
      'watchclub.web': web,
      'watchclub.mobile': mobile,
      'watchclub.castReceiver': castReceiver,
      'watchclub.server': server,
      'watchclub.database': database,
      filesystem,
      metadataProviders: providers.bounds,
      ...providers.children,
      automationApps: apps.bounds,
      ...apps.children,
    },
    arrows: {
      'user->watchclub.web': arrow([user.x + 64, user.y + HEIGHT], [center(web), web.y], 'left'),
      'administrator->watchclub.web': arrow(
        [web.x + 80, administrator.y + HEIGHT],
        [web.x + 80, web.y],
        'left',
      ),
      'user->watchclub.castReceiver': arrow(
        [centerX, user.y + HEIGHT],
        [centerX, castReceiver.y],
        'right',
      ),
      'user->watchclub.mobile': arrow(
        [right(user) - 64, user.y + HEIGHT],
        [center(mobile), mobile.y],
        'right',
      ),
      'watchclub.web->watchclub.castReceiver': arrow(
        [right(web), clientsMiddle],
        [castReceiver.x, clientsMiddle],
        'above',
      ),
      'watchclub.mobile->watchclub.castReceiver': arrow(
        [mobile.x, clientsMiddle],
        [right(castReceiver), clientsMiddle],
        'above',
      ),
      'watchclub.web->watchclub.server': arrow(
        [center(web), web.y + HEIGHT],
        [server.x + 64, server.y],
        'left',
      ),
      'watchclub.castReceiver->watchclub.server': arrow(
        [centerX, castReceiver.y + HEIGHT],
        [centerX, server.y],
        'right',
      ),
      'watchclub.mobile->watchclub.server': arrow(
        [center(mobile), mobile.y + HEIGHT],
        [right(server) - 64, server.y],
        'right',
      ),
      'watchclub.server->watchclub.database': arrow(
        [server.x + 64, server.y + HEIGHT],
        [right(database) - 64, database.y],
        'left',
      ),
      'watchclub.server->observability': arrow(
        [centerX, server.y + HEIGHT],
        [centerX, observability.y],
        'right',
      ),
      'watchclub.server->metadataProviders': arrow(
        [server.x, middle],
        [right(providers.bounds), middle],
        'above',
        {between: [right(providers.bounds), frameX]},
      ),
      'watchclub.server->automationApps': arrow(
        [right(server), middle],
        [apps.bounds.x, middle],
        'above',
        {between: [right(watchclub), apps.bounds.x]},
      ),
      'watchclub.server->filesystem': route(
        [
          [right(server), server.y + HEIGHT - 40],
          [betweenGroups, server.y + HEIGHT - 40],
          [betweenGroups, filesystemMiddle],
          [filesystem.x, filesystemMiddle],
        ],
        'above',
        {segment: 2},
      ),
    },
  };
}

function serverComponents() {
  const right = b => b.x + b.width;
  const center = b => b.x + WIDTH / 2;
  const bottom = b => b.y + b.height;

  // The server: its entry points on top, the jobs above Contents and the API in the middle, and the
  // domains below them in their own box
  const columnsGap = 120;
  const entryRow = 160;
  const domainsFrameY = entryRow + HEIGHT + 120;
  const domainsRow = domainsFrameY + PADDING_TOP;
  const groupRows = [domainsRow - HEIGHT - 40, domainsRow, domainsRow + HEIGHT + 40];
  const providers = group(-PADDING, groupRows, [
    'metadataProviders.tmdb',
    'metadataProviders.hardcover',
    'metadataProviders.sportarr',
  ]);
  const serverX = right(providers.bounds) + GROUP_GAP;
  const domainsFrameX = serverX + PADDING;
  const column = i => domainsFrameX + PADDING + i * (WIDTH + columnsGap);
  // Sources last, next to the systems it imports from
  const [contents, accounts, conversations, requests, library, serverSources] = [
    0, 1, 2, 3, 4, 5,
  ].map(i => box(column(i), domainsRow));
  const domains = {
    x: domainsFrameX,
    y: domainsFrameY,
    width: 6 * WIDTH + 5 * columnsGap + 2 * PADDING,
    height: domainsRow + HEIGHT + PADDING - domainsFrameY,
  };
  const jobs = box(contents.x, entryRow);
  const api = box(domains.x + domains.width / 2 - WIDTH / 2, entryRow);
  const server = {
    x: serverX,
    y: entryRow - PADDING_TOP,
    width: domains.width + 2 * PADDING,
    height: bottom(domains) + PADDING - (entryRow - PADDING_TOP),
  };

  // The clients above, as in the Containers view, and the database below
  const clientsGap = 120;
  const castReceiver = box(api.x, server.y - 160 - HEIGHT);
  const web = box(api.x - WIDTH - clientsGap, castReceiver.y);
  const mobile = box(api.x + WIDTH + clientsGap, castReceiver.y);
  const database = box(api.x, bottom(server) + 160);
  const apps = group(right(server) + GROUP_GAP, groupRows, [
    'automationApps.radarr',
    'automationApps.sonarr',
    'automationApps.sportarr',
  ]);
  // Below Sources, beside the database
  const filesystem = box(serverSources.x, database.y);
  const domainsMiddle = domainsRow + HEIGHT / 2;
  const betweenColumns = right(contents) + columnsGap / 2;
  const filesystemMiddle = filesystem.y + HEIGHT / 2;

  return {
    nodes: {
      'watchclub.web': web,
      'watchclub.castReceiver': castReceiver,
      'watchclub.mobile': mobile,
      'watchclub.server': server,
      'watchclub.server.api': api,
      'watchclub.server.jobs': jobs,
      'watchclub.server.domains': domains,
      'watchclub.server.domains.contents': contents,
      'watchclub.server.domains.accounts': accounts,
      'watchclub.server.domains.conversations': conversations,
      'watchclub.server.domains.requests': requests,
      'watchclub.server.domains.library': library,
      'watchclub.server.domains.sources': serverSources,
      'watchclub.database': database,
      filesystem,
      metadataProviders: providers.bounds,
      ...providers.children,
      automationApps: apps.bounds,
      ...apps.children,
    },
    arrows: {
      'watchclub.web->watchclub.server.api': arrow(
        [center(web), bottom(web)],
        [api.x + 64, api.y],
        'left',
      ),
      'watchclub.castReceiver->watchclub.server.api': arrow(
        [center(castReceiver), bottom(castReceiver)],
        [center(api), api.y],
        'right',
      ),
      'watchclub.mobile->watchclub.server.api': arrow(
        [center(mobile), bottom(mobile)],
        [right(api) - 64, api.y],
        'right',
      ),
      'watchclub.server.api->watchclub.server.domains': arrow(
        [center(api), bottom(api)],
        [center(api), domains.y],
        'right',
      ),
      'watchclub.server.jobs->watchclub.server.domains': arrow(
        [center(jobs), bottom(jobs)],
        [center(jobs), domains.y],
        'right',
      ),
      // Between Contents and Accounts, then beside the database, which the other arrows don't reach
      'watchclub.server.jobs->watchclub.database': route(
        [
          [right(jobs), jobs.y + HEIGHT / 2],
          [betweenColumns, jobs.y + HEIGHT / 2],
          [betweenColumns, database.y + HEIGHT / 2],
          [database.x, database.y + HEIGHT / 2],
        ],
        'above',
        {segment: 2},
      ),
      'watchclub.server.domains->watchclub.database': arrow(
        [center(api), bottom(domains)],
        [center(api), database.y],
        'right',
      ),
      'watchclub.server.domains.contents->metadataProviders': arrow(
        [contents.x, domainsMiddle],
        [right(providers.bounds), domainsMiddle],
        'above',
        {between: [right(providers.bounds), serverX]},
      ),
      'watchclub.server.domains.sources->automationApps': arrow(
        [right(serverSources), domainsMiddle],
        [apps.bounds.x, domainsMiddle],
        'above',
        {between: [right(server), apps.bounds.x]},
      ),
      'watchclub.server.domains.sources->filesystem': arrow(
        [center(serverSources), bottom(serverSources)],
        [center(filesystem), filesystem.y],
        'right',
      ),
      // Down beside the database, then into the Filesystem's side
      'watchclub.server.domains.library->filesystem': route(
        [
          [center(library), bottom(library)],
          [center(library), filesystemMiddle],
          [filesystem.x, filesystemMiddle],
        ],
        'left',
      ),
    },
  };
}

/**
 * A straight arrow, which stops short of its target for the arrowhead. Its label goes beside it, at
 * `at` of its length, or above it, centered between `between`'s two x when given.
 */
function arrow(from, to, side, options) {
  return route([from, to], side, options);
}

/**
 * An arrow along straight segments through `corners`, which stops short of its target for the
 * arrowhead. Its label goes beside its segment number `segment`, as `arrow` places it.
 */
function route(corners, side, {segment = 0, between, at = 0.5} = {}) {
  const [last, target] = corners.slice(-2);
  const length = Math.hypot(target[0] - last[0], target[1] - last[1]);
  const end = [
    target[0] - ((target[0] - last[0]) * ARROWHEAD) / length,
    target[1] - ((target[1] - last[1]) * ARROWHEAD) / length,
  ];
  const ends = [...corners.slice(0, -1), end];
  const points = [ends[0]];
  for (let i = 1; i < ends.length; i++) {
    const [a, b] = [ends[i - 1], ends[i]];
    for (const t of [1, 2, 3]) {
      points.push([a[0] + ((b[0] - a[0]) * t) / 3, a[1] + ((b[1] - a[1]) * t) / 3]);
    }
  }
  return {
    points: points.map(([x, y]) => [Math.round(x), Math.round(y)]),
    side,
    between,
    at,
    labelSegment: [ends[segment], ends[segment + 1]],
  };
}

/** Returns the view with its nodes and arrows placed as `nodes` and `arrows` say. */
function placeOnGrid(view, {nodes, arrows}) {
  view = structuredClone(view);

  for (const node of view.nodes) {
    if (!nodes[node.id]) {
      throw new Error(`${view.id}: no position for ${node.id}`);
    }
    Object.assign(node, nodes[node.id]);
  }

  for (const edge of view.edges) {
    const arrow = arrows[`${edge.source}->${edge.target}`];
    if (!arrow) {
      throw new Error(`${view.id}: no arrow for ${edge.source}->${edge.target}`);
    }
    edge.points = arrow.points;
    edge.controlPoints = null;
    const [start, end] = arrow.labelSegment;
    const middle = [
      start[0] + (end[0] - start[0]) * arrow.at,
      start[1] + (end[1] - start[1]) * arrow.at,
    ];
    const {width, height} = edge.labelBBox;
    const top = middle[1] - height / 2;
    // Where the arrow is at the label's top and bottom, so that a slanted arrow misses the label
    const xAt = y =>
      end[1] === start[1]
        ? middle[0]
        : start[0] + ((end[0] - start[0]) * (y - start[1])) / (end[1] - start[1]);
    const reach = [xAt(top), xAt(top + height)];
    const centerX = arrow.between ? (arrow.between[0] + arrow.between[1]) / 2 : middle[0];
    const position = {
      right: {x: Math.max(...reach) + 10, y: top},
      left: {x: Math.min(...reach) - 10 - width, y: top},
      above: {x: centerX - width / 2, y: middle[1] - height - 8},
      below: {x: centerX - width / 2, y: middle[1] + 8},
    }[arrow.side];
    edge.labelBBox = {x: Math.round(position.x), y: Math.round(position.y), width, height};
  }

  // Around every box, label and arrow
  const boxes = [...view.nodes, ...view.edges.map(e => e.labelBBox)];
  const points = view.edges.flatMap(e => e.points);
  const minX = Math.min(...boxes.map(n => n.x), ...points.map(([x]) => x));
  const minY = Math.min(...boxes.map(n => n.y), ...points.map(([, y]) => y));
  const maxX = Math.max(...boxes.map(n => n.x + n.width), ...points.map(([x]) => x));
  const maxY = Math.max(...boxes.map(n => n.y + n.height), ...points.map(([, y]) => y));
  view.bounds = {x: minX - 20, y: minY - 20, width: maxX - minX + 40, height: maxY - minY + 40};
  return view;
}
