/**
 * A web link of the About window and the licences list (R9, R11): a real
 * `<a href>` (copyable, keyboard reachable) whose click opens the address
 * in the browser through the core (`OpenLink`).
 */
import type { MouseEvent, ReactNode } from "react";
import { useComposeContext } from "../../state/hooks";
import { openMailLink } from "../../widgets/ReaderLinks";

export function WebLink({
  part,
  href,
  name,
  children,
}: {
  /** `data-part` of the link. */
  part: string;
  href: string;
  /** `data-link`: which link it is (tests and themes). */
  name?: string;
  children: ReactNode;
}) {
  const ctx = useComposeContext();
  const open = (event: MouseEvent<HTMLAnchorElement>) => {
    event.preventDefault();
    void openMailLink(ctx, href);
  };
  return (
    <a data-part={part} data-link={name} href={href} onClick={open}>
      {children}
    </a>
  );
}
