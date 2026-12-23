import type { ReactNode } from "react";

interface Props<K extends string> {
  active: K;
  /** Every variant, not only the active one: each reserves its height. */
  variants: ReadonlyArray<readonly [K, ReactNode]>;
}

/**
 * Shows one of several variants in the same place without moving what follows.
 *
 * All variants share one grid cell, so the cell is as tall as the tallest one
 * in every language and at every width. The others are `visibility: hidden`,
 * which also takes them out of the tab order and the accessibility tree.
 */
export function Swap<K extends string>({ active, variants }: Props<K>) {
  return (
    <div className="swap">
      {variants.map(([id, node]) => (
        <div key={id} className={id === active ? undefined : "swap-off"}>
          {node}
        </div>
      ))}
    </div>
  );
}
