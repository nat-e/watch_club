// Draws the data model and the code views as rows, which scripts/architecture-rows.mjs lays out:
// a table's columns, a struct's fields and a module's functions, each with its doc. In the compare
// view of a diff, colors each row by what the diff does to it. Other elements keep LikeC4's boxes.
// In sequences, draws a database transaction, a `try 'transaction'` block, as one frame.
import {
  compoundElementNode,
  DefaultHandles,
  defaultNodeRenderer,
  defineCustomComponents,
  defineNode,
  ElementNodeContainer,
  elementNode,
} from 'likec4/react';
import type {ReactNode} from 'react';

const DefaultElementNode = defaultNodeRenderer('element');
const DefaultCompoundNode = defaultNodeRenderer('compound-element');
const DefaultSubflow = defaultNodeRenderer('seq-subflow');

/** The kinds of the frames of rows, whose titles keep their case, such as `accounts::sessions` */
const FRAME_KINDS = new Set(['table', 'module', 'struct', 'enum', 'enumVariant']);

/** The texts of a row: its code, such as a function's signature, and its doc. */
interface RowTexts {
  code: ReactNode;
  doc?: string;
}

/** Returns the texts of an element drawn as a row, or null for other elements. */
function rowTexts(kind: string, title: string, metadata: (key: string) => string): RowTexts | null {
  const doc = metadata('doc') || undefined;
  switch (kind) {
    case 'column':
      return {
        code: (
          <>
            <b>{title}</b>
            <span className="row-type">{metadata('type')}</span>
          </>
        ),
        doc,
      };
    case 'field':
      return {
        code: (
          <>
            <b>{title}</b>: <span className="row-signature">{metadata('type')}</span>
          </>
        ),
        doc,
      };
    case 'function':
      return {
        code: (
          <>
            {metadata('visibility') && `${metadata('visibility')} `}fn <b>{title}</b>
            <span className="row-signature">{metadata('signature')}</span>
          </>
        ),
        doc,
      };
    case 'struct':
    case 'enum': {
      // A struct or an enum without children: a single value, or variants without fields
      const [keyword, name] = title.split(' ');
      return {
        code: (
          <>
            {keyword} <b>{name}</b>
            <span className="row-signature">{metadata('type')}</span>
          </>
        ),
        doc,
      };
    }
    default:
      return null;
  }
}

/** A row of a table, a struct or a module, or LikeC4's box for other elements. */
const Row = elementNode(({nodeProps, nodeModel}) => {
  const element = nodeModel.element;
  const metadata = (key: string) => String(element.getMetadata(key) ?? '');
  const texts = rowTexts(element.kind, nodeProps.data.title, metadata);
  if (!texts) {
    return <DefaultElementNode {...nodeProps} />;
  }
  return (
    <ElementNodeContainer nodeProps={nodeProps}>
      <div className={`row row-${element.kind}`}>
        <div className="row-code">{texts.code}</div>
        {texts.doc && <div className="row-doc">{texts.doc}</div>}
      </div>
      <DefaultHandles />
    </ElementNodeContainer>
  );
});

/** LikeC4's frame, with the title as written in the code and the doc under it. */
const Frame = compoundElementNode(({nodeProps, nodeModel}) => {
  const element = nodeModel.element;
  if (!FRAME_KINDS.has(element.kind)) {
    return <DefaultCompoundNode {...nodeProps} />;
  }
  const doc = element.getMetadata('doc');
  return (
    <div className="row-frame" style={{display: 'contents'}}>
      <DefaultCompoundNode {...nodeProps} />
      {doc && <div className="row-frame-doc">{String(doc)}</div>}
    </div>
  );
});

/**
 * A block of a sequence. LikeC4 has no block for a database transaction, so sequences write one
 * as `try 'transaction'`: its `try` frame is left out, and its branch, whose title it holds, is a
 * frame labelled "transaction".
 */
const Subflow = defineNode.seqSubflow(nodeProps => {
  const {flowType, title} = nodeProps.data;
  if (flowType === 'try') {
    return null;
  }
  if (flowType === 'try-block' && title === 'transaction') {
    return (
      <div className="transaction">
        <span className="transaction-label">transaction</span>
      </div>
    );
  }
  return <DefaultSubflow {...nodeProps} />;
});

// The sizes must match those scripts/architecture-rows.mjs lays rows out with. LikeC4 marks each
// node of a compare view with a `likec4-diff-<status>` class
const CSS = `
  .row {
    position: absolute;
    inset: 0;
    display: flex;
    flex-direction: column;
    justify-content: center;
    gap: 3px;
    padding: 6px 12px;
    background: #ffffff;
    border-bottom: 1px solid #e2e8f0;
    color: #0f172a;
    text-align: left;
  }
  .row-code {
    font: 13px/18px ui-monospace, SFMono-Regular, Menlo, monospace;
    padding-left: 4ch;
    text-indent: -4ch;
    overflow-wrap: anywhere;
  }
  .row-code b { font-weight: 700; }
  .row-signature, .row-type { color: #475569; }
  .row-column .row-code { display: flex; padding-left: 0; text-indent: 0; }
  .row-column .row-type { margin-left: auto; }
  .row-doc, .row-frame-doc {
    font: 12px/16px system-ui, sans-serif;
    color: #64748b;
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    overflow: hidden;
  }
  .row-field .row-doc, .row-column .row-doc { -webkit-line-clamp: 1; }
  .row-frame-doc {
    position: absolute;
    top: 34px;
    left: 16px;
    right: 16px;
    color: #475569;
    pointer-events: none;
  }
  .row-frame * { text-transform: none !important; }
  .likec4-diff-added .row { background: #dcfce7; box-shadow: inset 4px 0 #16a34a; }
  .likec4-diff-removed .row { background: #fee2e2; box-shadow: inset 4px 0 #dc2626; }
  .likec4-diff-removed .row-code { text-decoration: line-through; }
  .likec4-diff-modified .row { background: #ffedd5; box-shadow: inset 4px 0 #ea580c; }
  .transaction {
    position: absolute;
    inset: 0;
    border: 2px dashed #64748b;
    border-radius: 8px;
    background: rgb(100 116 139 / 6%);
    pointer-events: none;
  }
  .transaction-label {
    position: absolute;
    top: 6px;
    left: 10px;
    font: 600 12px/16px system-ui, sans-serif;
    color: #475569;
    text-transform: uppercase;
    letter-spacing: 0.04em;
  }
`;

// biome-ignore lint/style/noDefaultExport: LikeC4 reads the customization from the default export
export default defineCustomComponents(({wrap}) => ({
  // biome-ignore lint/style/useNamingConvention: the name of the component LikeC4 lets us wrap
  LikeC4Diagram: wrap(({Original, ...props}) => (
    <>
      <style>{CSS}</style>
      <Original
        {...props}
        renderNodes={{
          ...props.renderNodes,
          element: Row,
          compoundElement: Frame,
          seqSubflow: Subflow,
        }}
      />
    </>
  )),
}));
