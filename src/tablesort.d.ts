// tablesort ships no types and @types/tablesort does not exist.
declare module 'tablesort' {
  interface TablesortOptions {
    descending?: boolean;
    sortAttribute?: string;
  }

  class Tablesort {
    constructor(table: HTMLTableElement, options?: TablesortOptions);
    refresh(): void;
    static extend(
      name: string,
      pattern: (item: string) => boolean,
      sort: (a: string, b: string) => number,
    ): void;
  }

  export default Tablesort;
}
