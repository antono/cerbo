/**
 * Files attached to a message to the agent (change `agent-attachments`): the
 * limits, what the composer holds and what goes to the daemon.
 */

import { classifyPaste, looksLikeCopiedPaths } from '../attachment-drop';

/** The most files one message carries. */
export const MAX_ATTACHMENTS = 10;
/** The most bytes of one attached file. */
export const MAX_ATTACHMENT_BYTES = 10 * 1024 * 1024;
/** The most bytes of all the files of one message. */
export const MAX_MESSAGE_ATTACHMENT_BYTES = 20 * 1024 * 1024;

/** A file in the composer or in a waiting message. */
export interface Attachment {
  id: number;
  name: string;
  /** The media type the browser knows; empty when it knows none. */
  mimeType: string;
  size: number;
  blob: Blob;
  /** An object URL of a picture, for its thumbnail. */
  preview?: string;
}

/** A file as it travels to the daemon; `data` is base64. */
export interface MessageFile {
  name: string;
  mime_type: string;
  data: string;
}

/** A file of a sent message as the feed records it. */
export interface AttachmentInfo {
  name: string;
  mime_type: string;
  /** Bytes. */
  size: number;
  /** The name of the stored file in the session's files directory. */
  file: string;
}

const MIB = 1024 * 1024;

/** `1 B`, `1.4 KB`, `2.5 MB`. */
export function formatSize(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < MIB) return `${(bytes / 1024).toFixed(1).replace(/\.0$/, '')} KB`;
  return `${(bytes / MIB).toFixed(1).replace(/\.0$/, '')} MB`;
}

/** Whether a thumbnail can be shown for the type. */
export function isPicture(mimeType: string): boolean {
  return /^image\/(png|jpeg|gif|webp|svg\+xml|bmp|avif)$/.test(mimeType);
}

export interface Admitted<T> {
  accepted: T[];
  /** Why some files were left out; null when all were taken. */
  problem: string | null;
}

/**
 * Which of `incoming` can join `current` within the limits, in order. A file
 * that does not fit is left out, and `problem` names the first reason.
 */
export function admit<T extends { name: string; size: number }>(current: readonly { size: number }[], incoming: readonly T[]): Admitted<T> {
  const accepted: T[] = [];
  let problem: string | null = null;
  let count = current.length;
  let total = current.reduce((sum, a) => sum + a.size, 0);
  for (const file of incoming) {
    let why: string | null = null;
    if (count >= MAX_ATTACHMENTS) why = `A message takes at most ${MAX_ATTACHMENTS} files.`;
    else if (file.size > MAX_ATTACHMENT_BYTES) why = `${file.name} is too large: a file may be at most ${MAX_ATTACHMENT_BYTES / MIB} MiB.`;
    else if (total + file.size > MAX_MESSAGE_ATTACHMENT_BYTES)
      why = `${file.name} does not fit: the files of a message may be ${MAX_MESSAGE_ATTACHMENT_BYTES / MIB} MiB together.`;
    if (why) {
      problem ??= why;
      continue;
    }
    accepted.push(file);
    count += 1;
    total += file.size;
  }
  return { accepted, problem };
}

let nextId = 1;

/** A composer attachment of `blob`; a picture gets a preview URL. */
export function attachmentOf(blob: Blob, name: string, mimeType = blob.type): Attachment {
  const attachment: Attachment = { id: nextId++, name: name || 'file', mimeType, size: blob.size, blob };
  if (isPicture(mimeType) && typeof URL !== 'undefined' && typeof URL.createObjectURL === 'function') {
    attachment.preview = URL.createObjectURL(blob);
  }
  return attachment;
}

/** Give back the preview URLs of attachments that are gone. */
export function releaseAttachments(attachments: readonly Attachment[]): void {
  for (const a of attachments) {
    if (a.preview) URL.revokeObjectURL(a.preview);
  }
}

/** Bytes as base64 (standard alphabet, padded). */
export function toBase64(bytes: Uint8Array): string {
  let binary = '';
  const step = 0x8000;
  for (let i = 0; i < bytes.length; i += step) {
    binary += String.fromCharCode(...bytes.subarray(i, i + step));
  }
  return btoa(binary);
}

export function fromBase64(data: string): Uint8Array<ArrayBuffer> {
  const binary = atob(data);
  const bytes = new Uint8Array(binary.length);
  for (let i = 0; i < binary.length; i += 1) bytes[i] = binary.charCodeAt(i);
  return bytes;
}

/** The attachment as the daemon takes it. */
export async function toMessageFile(attachment: Attachment): Promise<MessageFile> {
  const bytes = new Uint8Array(await attachment.blob.arrayBuffer());
  return { name: attachment.name, mime_type: attachment.mimeType, data: toBase64(bytes) };
}

/** A file read by the app (a dropped path) as a composer attachment. */
export function fromMessageFile(file: MessageFile): Attachment {
  const type = file.mime_type || typeByName(file.name);
  return attachmentOf(new Blob([fromBase64(file.data)], { type }), file.name, type);
}

const PICTURE_TYPES: Record<string, string> = {
  png: 'image/png',
  jpg: 'image/jpeg',
  jpeg: 'image/jpeg',
  gif: 'image/gif',
  webp: 'image/webp',
  svg: 'image/svg+xml',
};

/** The picture type of a file name, for the thumbnail; empty for anything else (the daemon tells the rest). */
export function typeByName(name: string): string {
  const ext = name.includes('.') ? name.slice(name.lastIndexOf('.') + 1).toLowerCase() : '';
  return PICTURE_TYPES[ext] ?? '';
}

/** The files of a paste or a drop; empty when it carries none. */
export function filesOf(transfer: DataTransfer | null | undefined): File[] {
  if (!transfer) return [];
  const files = Array.from(transfer.files ?? []);
  if (files.length > 0) return files;
  // Some webviews expose a pasted picture only as an item.
  return Array.from(transfer.items ?? [])
    .filter((item) => item.kind === 'file')
    .map((item) => item.getAsFile())
    .filter((file): file is File => file !== null);
}

/** What a paste into the composer brings. */
export type Pasted =
  | { kind: 'files'; files: File[] }
  | { kind: 'paths'; paths: string[] }
  /** Nothing the webview exposed: ask the system clipboard, else paste `text`. */
  | { kind: 'clipboard'; text: string }
  | { kind: 'text'; text: string };

/**
 * Sort a paste: files copied in a file manager go by path, file data is
 * attached, text is pasted. A paste with no file and no text (a picture the
 * webview did not expose), or with only the path list a file manager leaves
 * beside copied files, asks the system clipboard (change
 * `agent-attachment-tools`).
 */
export function classifyComposerPaste(transfer: DataTransfer | null | undefined): Pasted {
  if (!transfer) return { kind: 'clipboard', text: '' };
  const content = classifyPaste(transfer);
  if (content.kind === 'paths') return { kind: 'paths', paths: content.paths };
  const files = filesOf(transfer);
  if (files.length > 0) return { kind: 'files', files };
  const text = transfer.getData('text/plain');
  if (!text.trim() || looksLikeCopiedPaths(text)) return { kind: 'clipboard', text };
  return { kind: 'text', text };
}
