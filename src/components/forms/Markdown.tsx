import { openUrl } from "@tauri-apps/plugin-opener";
import type { ReactNode } from "react";
import ReactMarkdown, { type Components } from "react-markdown";
import remarkGfm from "remark-gfm";
import { cx } from "../ui";

/** How Markdown that Scout did not write itself (a model's answer, release notes, a channel's
 *  help) is rendered: links open in the system browser, and images are never loaded, since the
 *  text could point one at any server. The image's link is shown instead. */
export function safeMarkdown(open: (href: string) => void): Components {
  const link = (href: string | undefined, children: ReactNode) => (
    <a
      href={href}
      onClick={(e) => {
        e.preventDefault();
        if (href) open(href);
      }}
    >
      {children}
    </a>
  );
  return {
    a: ({ href, children }) => link(href, children),
    img: ({ src, alt }) => link(typeof src === "string" ? src : undefined, alt || "image"),
  };
}

const components = safeMarkdown((href) => void openUrl(href).catch(() => undefined));

/** Compact Markdown renderer for help text. Links open in the system browser. */
export function Markdown({ children, className }: { children: string; className?: string }) {
  return (
    <div
      className={cx(
        "prose prose-sm max-w-none selectable text-[12.5px] leading-relaxed dark:prose-invert",
        "prose-headings:text-fg prose-p:text-muted prose-li:text-muted prose-strong:text-fg prose-code:text-fg",
        "prose-code:before:content-none prose-code:after:content-none prose-code:rounded prose-code:bg-subtle prose-code:px-1 prose-code:py-px prose-code:font-normal",
        "prose-a:text-fg prose-a:underline-offset-2 prose-ol:pl-4 prose-ul:pl-4",
        className,
      )}
    >
      <ReactMarkdown remarkPlugins={[remarkGfm]} components={components}>
        {children}
      </ReactMarkdown>
    </div>
  );
}
