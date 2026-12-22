// Telling text that names a paper (a DOI, an id, a link) from words to search for.

const ONE_REF = /^(https?:\/\/\S+|(doi:)?10\.\d{4,9}\/\S+|(arxiv:)?\d{4}\.\d{4,5}(v\d+)?|(pmid:?|pubmed:)\d{1,9}|(openalex:)?W\d+)$/i;

/** Whether the text is a DOI, an arXiv, PubMed or OpenAlex id, or a link: or several of them. */
export function isPaperRef(text: string): boolean {
  const parts = text
    .replace(/\b(doi|arxiv|pmid|pubmed|openalex):\s+/gi, "$1:")
    .split(/[\s,;]+/)
    .filter(Boolean);
  return parts.length > 0 && parts.every((p) => ONE_REF.test(p));
}
