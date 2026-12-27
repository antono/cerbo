/**
 * What the cards and edges of the canvas editor ask of it: Svelte Flow makes
 * them from `nodeTypes` and `edgeTypes`, so they reach the editor through a
 * Svelte context rather than props.
 */
import { getContext, setContext } from 'svelte';
import type { PrefixMap } from '../../mention-plugin';

export interface CanvasEditorContext {
  /** Edit the Markdown of text card `id` (a double-click on it). */
  editText(id: string): void;
  /** Edit the label of edge `id` (a double-click on the edge or its label). */
  editLabel(id: string): void;
  /** Open object `uuid` the way its kind opens. */
  openObject(uuid: string): void;
  /** Open a link card's web page in the browser. */
  openLink(url: string): void;
  /** Work the groups out again after a card was resized. */
  relayout(): void;
  /** Whether the canvas is in edit mode (the app's editorTab is `write`). */
  editing(): boolean;
  /** The open vault's id, for `cerbo:` links with a vault. */
  vaultId(): string | null;
  /** The vault's prefixes, for edge labels that name a property. */
  prefixes(): PrefixMap | null;
}

const KEY = Symbol('canvas-editor');

export function setCanvasEditor(context: CanvasEditorContext): void {
  setContext(KEY, context);
}

export function canvasEditor(): CanvasEditorContext {
  const context = getContext<CanvasEditorContext | undefined>(KEY);
  if (!context) throw new Error('A canvas card must be inside the canvas editor');
  return context;
}
