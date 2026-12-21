// The whole Lucide palette, so an icon can be picked by sight and name in the
// catalog. Only the catalog imports it this broadly; the app imports the
// icons it uses.
import * as lucide from 'lucide-svelte';

const skip = new Set(['icons', 'default', 'defaultAttributes', 'Icon', 'createLucideIcon']);

// Every icon is exported three times (Name, NameIcon, LucideName); keep one.
export const icons: Record<string, typeof lucide.Icon> = Object.fromEntries(
  Object.entries(lucide)
    .filter(([name, value]) => {
      if (skip.has(name)) return false;
      if (name.endsWith('Icon') || name.startsWith('Lucide')) return false;
      return typeof value === 'function' || typeof value === 'object';
    })
    .sort(([a], [b]) => a.localeCompare(b)),
);
