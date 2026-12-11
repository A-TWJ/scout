import { BellRing, Gauge, Radar } from "lucide-react";
import type { ReactNode } from "react";
import { Logo } from "../../../components/forms/brand";
import { Button } from "../../../components/ui";

export function WelcomeStep({ onNext }: { onNext: () => void }) {
  return (
    <div className="flex flex-col items-center text-center">
      <Logo size={84} className="shadow-pop" />
      <h1 className="mt-8 text-[34px] font-semibold leading-tight tracking-[-0.03em] text-fg">Follow any field without drowning in it.</h1>
      <p className="mt-3 max-w-[48ch] text-[14px] leading-relaxed text-muted">
        Scout watches papers, news, forums and code for the topics you care about, and uses your own AI to tell you what is worth reading.
      </p>

      <ul className="mt-10 grid w-full grid-cols-3 gap-3 text-left">
        <Feature icon={<Radar size={17} />} title="Watches everything">
          arXiv, OpenAlex, RSS, Reddit, Hacker News, GitHub and more, on a schedule.
        </Feature>
        <Feature icon={<Gauge size={17} />} title="Scores value and risk">
          Every item gets a usefulness score and a hype and weak-evidence score, measured against your profile.
        </Feature>
        <Feature icon={<BellRing size={17} />} title="Tells you what matters">
          Only items that clear your bar reach your desktop, phone or team chat.
        </Feature>
      </ul>

      <Button variant="primary" size="lg" className="mt-10 px-6" onClick={onNext}>
        Get started
      </Button>
      <p className="mt-3 text-[12px] text-faint">Takes about two minutes. Everything stays on this computer.</p>
    </div>
  );
}

function Feature({ icon, title, children }: { icon: ReactNode; title: string; children: ReactNode }) {
  return (
    <li className="rounded-xl border border-border bg-surface p-4 shadow-card">
      <span className="flex h-8 w-8 items-center justify-center rounded-lg bg-accent text-accent-fg">{icon}</span>
      <div className="mt-3 text-[13.5px] font-semibold text-fg">{title}</div>
      <div className="mt-1 text-[12.5px] leading-relaxed text-muted">{children}</div>
    </li>
  );
}
