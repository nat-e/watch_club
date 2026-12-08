// Draws the data model's tables as frames with their doc, and their columns as rows, which
// scripts/architecture-rows.mjs lays out. Other elements keep LikeC4's boxes.
import {
  compoundElementNode,
  DefaultHandles,
  defaultNodeRenderer,
  defineCustomComponents,
  ElementNodeContainer,
  elementNode,
} from 'likec4/react';

const DefaultElementNode = defaultNodeRenderer('element');
const DefaultCompoundNode = defaultNodeRenderer('compound-element');

/** A table's column, as a row with its name, type and doc, or LikeC4's box for other elements. */
const Row = elementNode(({nodeProps, nodeModel}) => {
  const element = nodeModel.element;
  if (element.kind !== 'column') {
    return <DefaultElementNode {...nodeProps} />;
  }
  const type = element.getMetadata('type');
  const doc = element.getMetadata('doc');
  return (
    <ElementNodeContainer nodeProps={nodeProps}>
      <div className="row">
        <div className="row-code">
          <b>{nodeProps.data.title}</b>
          <span className="row-type">{type && String(type)}</span>
        </div>
        {doc && <div className="row-doc">{String(doc)}</div>}
      </div>
      <DefaultHandles />
    </ElementNodeContainer>
  );
});

/** LikeC4's frame of a table, with its name as the migrations write it and its doc under it. */
const Frame = compoundElementNode(({nodeProps, nodeModel}) => {
  const element = nodeModel.element;
  if (element.kind !== 'table') {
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

// The sizes must match those scripts/architecture-rows.mjs lays rows out with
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
    display: flex;
    font: 13px/18px ui-monospace, SFMono-Regular, Menlo, monospace;
    overflow-wrap: anywhere;
  }
  .row-code b { font-weight: 700; }
  .row-type { margin-left: auto; color: #475569; }
  .row-doc, .row-frame-doc {
    font: 12px/16px system-ui, sans-serif;
    color: #64748b;
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    overflow: hidden;
  }
  .row-doc { -webkit-line-clamp: 1; }
  .row-frame-doc {
    position: absolute;
    top: 34px;
    left: 16px;
    right: 16px;
    color: #475569;
    pointer-events: none;
  }
  .row-frame * { text-transform: none !important; }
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
        }}
      />
    </>
  )),
}));
