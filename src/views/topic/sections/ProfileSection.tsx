import { ChipInput } from "../../../components/forms/ChipInput";
import { Label } from "../../../components/forms/layout";
import { Textarea } from "../../../components/ui";
import { SuggestImprovementsButton } from "../SuggestImprovements";
import type { SectionProps } from "../topicMeta";
import { EditorSection } from "./EditorSection";

export function ProfileSection({ topic, set }: SectionProps) {
  return (
    <EditorSection
      id="profile"
      title="Your profile"
      description="Who you are and what you care about. Every item's value score is measured against this, so be specific about what is useful to you and what is noise. Thumbs up and down on items teach Scout too."
      action={<SuggestImprovementsButton topic={topic} set={set} />}
    >
      <Textarea
        value={topic.profile}
        rows={7}
        placeholder={
          "I'm a backend engineer running PostgreSQL at scale.\nUseful: new releases, performance techniques with real benchmarks, migration stories, security advisories.\nNot useful: market news, funding rounds, beginner tutorials."
        }
        onChange={(e) => set({ profile: e.target.value })}
        className="text-[13.5px]"
      />
      <div className="mt-1 text-right text-[11.5px] tabular-nums text-faint">{topic.profile.trim().split(/\s+/).filter(Boolean).length} words</div>
    </EditorSection>
  );
}

export function KeywordsSection({ topic, set }: SectionProps) {
  return (
    <EditorSection
      id="keywords"
      title="Keywords"
      description="Sources that search (arXiv, OpenAlex, Hacker News…) use these terms. Items with an excluded word or phrase in their title or abstract are dropped before any AI call."
    >
      <Label>Search for</Label>
      <ChipInput value={topic.keywords} onChange={(keywords) => set({ keywords })} placeholder="Type a keyword or phrase and press Enter" />
      <div className="mt-4">
        <Label>Exclude</Label>
        <ChipInput value={topic.excludedKeywords} onChange={(excludedKeywords) => set({ excludedKeywords })} tone="bad" placeholder="e.g. sponsored, webinar" />
        <div className="mt-1 text-xs text-muted">Whole words and phrases, plurals included. End a word with * to also drop longer words that start with it. Test topic shows what they drop.</div>
      </div>
    </EditorSection>
  );
}
