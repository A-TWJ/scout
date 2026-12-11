import { openUrl } from "@tauri-apps/plugin-opener";
import ReactMarkdown from "react-markdown";
import remarkGfm from "remark-gfm";
import { cx } from "../ui";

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
      <ReactMarkdown
        remarkPlugins={[remarkGfm]}
        components={{
          a: ({ href, children }) => (
            <a
              href={href}
              onClick={(e) => {
                e.preventDefault();
                if (href) void openUrl(href).catch(() => undefined);
              }}
            >
              {children}
            </a>
          ),
        }}
      >
        {children}
      </ReactMarkdown>
    </div>
  );
}
