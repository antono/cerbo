/** `base`, or `base 2`, `base 3`… when a vault already has that name. */
export function freeVaultName(names: string[], base = 'Notes'): string {
  let name = base;
  for (let n = 2; names.includes(name); n++) name = `${base} ${n}`;
  return name;
}
