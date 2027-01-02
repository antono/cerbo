/**
 * In place of `viewers/registry`, which would bring every viewer into the
 * page: only the names of the attachments the application has a viewer for.
 */
export interface ViewedObject {
  uuid: string;
  title: string;
  objectType: string;
  file?: string | null;
}

export interface ViewerProps {
  object: ViewedObject;
}

const IMAGE = /\.(png|jpe?g|gif|webp|avif|svg|bmp|ico)$/i;

export function viewerFor(object: ViewedObject): { id: string; label: string } | null {
  if (object.objectType !== 'Attachment') return null;
  const file = object.file ?? object.title;
  if (IMAGE.test(file)) return { id: 'image', label: 'Image' };
  return /\.pdf$/i.test(file) ? { id: 'pdf', label: 'PDF' } : null;
}
