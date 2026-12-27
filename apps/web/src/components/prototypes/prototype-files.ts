/**
 * The prototypes in `apps/web/prototypes`, which Git ignores. Each one is a folder with a
 * `prototype.json`, which describes it, and a `.tsx` file per page, whose `PrototypePage` export
 * draws the page: `index.tsx` opens at `/dev/prototypes/<folder>`, and `x.tsx` at
 * `/dev/prototypes/<folder>/x`. Code the pages share goes in a subfolder.
 *
 * Only the dev server finds them: a production build holds none of their code.
 */
import type {ComponentType} from 'react';

/** A prototype, as the names of its files and its `prototype.json` describe it. */
export interface Prototype {
  /** The name of its folder, which its address shows, such as `browse-layout` */
  folder: string;
  /** Its name for people, or its folder's while its `prototype.json` is wrong */
  name: string;
  level?: Level;
  description?: string;
  /** The paths of its pages after its own, such as `x`, with `''` for `index.tsx` first */
  pages: string[];
  /** The problem with its `prototype.json` */
  error?: string;
}

/**
 * The distance between a prototype and the app: new ideas and data, a new layout of the same
 * information, or one element that varies.
 */
type Level = (typeof LEVELS)[number];

const LEVELS = ['explore', 'reshape', 'polish'] as const;

/** The contents of a `prototype.json`. */
interface Manifest {
  name: string;
  level?: Level;
  description?: string;
}

/** A page's file, once loaded. */
interface PageModule {
  // biome-ignore lint/style/useNamingConvention: the export names a component, as `<PrototypePage>`
  PrototypePage?: ComponentType;
}

// Only the dev server reads the folder: a production build replaces `import.meta.env.DEV` with
// false, and finds no prototypes. The pages' code loads only when they open, and `prototype.json`
// as text, so that a broken prototype can't break the others
const MANIFESTS = import.meta.env.DEV
  ? import.meta.glob<string>('/prototypes/*/prototype.json', {
      query: '?raw',
      import: 'default',
      eager: true,
    })
  : {};
const PAGES = import.meta.env.DEV ? import.meta.glob<PageModule>('/prototypes/*/*.tsx') : {};

/** Returns every prototype, by name. */
export function listPrototypes(): Prototype[] {
  const folders = new Set(
    [...Object.keys(MANIFESTS), ...Object.keys(PAGES)].map(path => splitPath(path).folder),
  );
  return [...folders]
    .map(folder => readPrototype(folder))
    .sort((first, second) => first.name.localeCompare(second.name));
}

/** Returns the prototype in `folder`, if there's one. */
export function findPrototype(folder: string): Prototype | undefined {
  return listPrototypes().find(prototype => prototype.folder === folder);
}

/**
 * Loads the page of the prototype in `folder` at `path`, `''` for its `index.tsx`, and resolves
 * to the component that draws it. Rejects with what's wrong when the page is missing or fails to
 * load.
 */
export async function loadPrototypePage(folder: string, path: string): Promise<ComponentType> {
  const file = `prototypes/${folder}/${path || 'index'}.tsx`;
  const load = PAGES[`/${file}`];
  if (!load) {
    throw new Error(`apps/web/${file} doesn't exist`);
  }

  const {PrototypePage: page} = await load();
  if (!page) {
    throw new Error(`apps/web/${file} must export its page as PrototypePage`);
  }
  return page;
}

/** Returns the prototype in `folder`, from the files the dev server found. */
function readPrototype(folder: string): Prototype {
  const pages = Object.keys(PAGES)
    .map(path => splitPath(path))
    .filter(file => file.folder === folder)
    .map(file => file.name.replace(/\.tsx$/, ''))
    .map(name => (name === 'index' ? '' : name))
    .sort();
  const prototype: Prototype = {folder, name: folder, pages};

  const manifest = MANIFESTS[`/prototypes/${folder}/prototype.json`];
  if (manifest === undefined) {
    return {...prototype, error: 'Add a prototype.json, with its name, level and description'};
  }
  try {
    return {...prototype, ...parseManifest(manifest)};
  } catch (error) {
    // JSON's syntax errors, and the ones `parseManifest` throws
    if (error instanceof Error) {
      return {...prototype, error: `Fix prototype.json: ${error.message}`};
    }
    throw error;
  }
}

/** Returns what a `prototype.json` says, or throws what's wrong with it. */
function parseManifest(text: string): Manifest {
  const manifest: unknown = JSON.parse(text);
  if (
    typeof manifest !== 'object' ||
    manifest === null ||
    !('name' in manifest) ||
    typeof manifest.name !== 'string'
  ) {
    throw new Error('it needs a name');
  }

  const level = 'level' in manifest ? LEVELS.find(each => each === manifest.level) : undefined;
  if ('level' in manifest && !level) {
    throw new Error(`its level must be one of ${LEVELS.join(', ')}`);
  }
  const description = 'description' in manifest ? manifest.description : undefined;
  if (description !== undefined && typeof description !== 'string') {
    throw new Error('its description must be text');
  }
  return {name: manifest.name, level, description};
}

/** Splits the path of a prototype's file, such as `/prototypes/<folder>/<name>`. */
function splitPath(path: string): {folder: string; name: string} {
  const [, , folder = '', name = ''] = path.split('/');
  return {folder, name};
}
