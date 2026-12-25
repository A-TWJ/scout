# AI providers

Scout has no AI of its own and no server in between: it calls the provider **you** configure, with **your** key, directly from your computer. You pay the provider for what you use (or nothing, with a local model).

Two kinds of provider are supported:

| Kind | Covers |
| ---- | ------ |
| **Anthropic** | Claude models through the Anthropic Messages API. Can read PDFs natively. |
| **OpenAI-compatible** | Anything that speaks the OpenAI Chat Completions API: OpenAI, OpenRouter, Ollama, LM Studio, Groq, Together, vLLM, llama.cpp server and many more. |

Add providers in **Settings → AI providers**. Presets fill in the details for Anthropic, OpenAI, OpenRouter, Ollama and LM Studio; "Custom" lets you enter any OpenAI-compatible endpoint. You can configure several and switch the active one at any time; all AI calls use the active provider.

## Provider settings

| Setting | Meaning |
| ------- | ------- |
| Name | Your label for it. |
| Base URL | API endpoint. Empty means the provider's default. |
| API key | Stored in the OS keychain, never in Scout's database. Optional for local servers. |
| Triage model | Reads **every** new item (title + abstract). Pick something cheap and fast. Chosen from a dropdown (see below). |
| Deep model | Reads full documents for deep analysis and drafts new topics. Pick something strong. |
| Native PDF | Anthropic only: send PDFs as documents so the model also sees figures and tables. Otherwise Scout extracts the text locally and sends that. |
| Prices | USD per million input and output tokens, for triage and deep models. Used only by the cost meter. Leave 0 if free or unknown. |

**Test** sends a tiny request and confirms the key and model work.

Each model field is a dropdown with three parts:

- **Common models**: a short list for Anthropic and OpenAI with a plain description. The one recommended for that job is marked ★, and picking one fills in its prices.
- **Available from this provider**: the models the server itself lists, loaded automatically once a key is stored (or straight away for local servers). Embedding and speech models are hidden. **Load models from provider** / **Refresh list** loads it on demand.
- **Custom model name…**: type any model id, with suggestions from the provider's list.

## Anthropic Claude

1. Create an account at [console.anthropic.com](https://console.anthropic.com), add billing, and create a key under **API keys**.
2. In Scout add the **Anthropic** preset and paste the key.
3. The dropdowns suggest **Claude Haiku** for triage and **Claude Sonnet** for deep analysis; Opus and Fable are stronger and cost more.
4. Leave **Native PDF** on for the best analysis of papers with figures and tables. It uses more input tokens than plain text.

## OpenAI

1. Create a key at [platform.openai.com/api-keys](https://platform.openai.com/api-keys) and add billing.
2. Add the **OpenAI** preset (base URL `https://api.openai.com/v1`) and paste the key.
3. Use a small "mini" class model for triage and a larger one for deep analysis.

## OpenRouter

[OpenRouter](https://openrouter.ai) gives one key for hundreds of models from many vendors, including free ones.

1. Create a key at [openrouter.ai/keys](https://openrouter.ai/keys).
2. Add the **OpenRouter** preset (base URL `https://openrouter.ai/api/v1`) and paste the key.
3. Model ids look like `vendor/model`, for example `anthropic/...` or `meta-llama/...`. They appear in the model dropdowns under **Available from this provider**.
4. Enter the model prices shown on OpenRouter if you want accurate cost tracking.

## Ollama (local, free, private)

[Ollama](https://ollama.com) runs open models on your own machine. Nothing leaves your computer except the source fetches themselves.

1. Install Ollama from [ollama.com/download](https://ollama.com/download) and start it (on Windows and macOS it runs in the tray; on Linux the installer sets up a service).
2. Download a model. For triage a small model is enough; for deep analysis use the largest model your hardware runs comfortably:

   ```sh
   ollama pull llama3.1:8b      # good general-purpose triage model
   ollama pull qwen2.5:14b      # stronger, needs ~10 GB of RAM or VRAM
   ```

3. In Scout add the **Ollama** preset. The base URL is `http://localhost:11434/v1`; no key is needed.
4. Press **List models**, pick your triage and deep models and press **Test**.

Tips:

- **Context length.** Ollama uses a short context window by default, which truncates long documents. Raise it for the server with the `OLLAMA_CONTEXT_LENGTH` environment variable (for example `OLLAMA_CONTEXT_LENGTH=16384`) and restart Ollama, or create a model variant with a larger `num_ctx`. Scout also sends shorter document excerpts to local servers.
- **Another machine.** To use Ollama on a different computer in your network, start it there with `OLLAMA_HOST=0.0.0.0` and use `http://<that-ip>:11434/v1` as the base URL.
- **Speed.** Triage runs once per new item. If scans feel slow, use a smaller triage model or lower **AI concurrency** in Settings (local servers often handle one or two requests at a time best).

## LM Studio (local)

1. Install [LM Studio](https://lmstudio.ai), download a model in the **Discover** tab and load it.
2. Start the server: **Developer** tab → **Start Server** (or `lms server start`).
3. In Scout add the **LM Studio** preset. The base URL is `http://localhost:1234/v1`; no key is needed.
4. Pick the loaded model with **List models** and press **Test**.

## Other OpenAI-compatible endpoints

Choose **Custom**, enter the base URL up to and including `/v1` (for example `https://api.groq.com/openai/v1`), the key and the model names. If the server needs no key, tick the option that makes the key optional.

### Structured output

Scout needs JSON results with specific fields. It first asks for them with tool calling, falls back to JSON mode if the server does not support tools, and finally to plain JSON in the reply. Most current models work. If you see "The model did not return a structured result" often, switch to a larger or more instruction-following model.

## Costs

Every AI call is recorded with its token counts. **Settings → Usage** shows calls, tokens and estimated cost per topic, per model and per day, using the prices in the provider settings. The **By kind of work** table splits it into triage, deep analysis, questions, citation graph scoring and the rest. Input read from or written to Anthropic's prompt cache is counted at what it is billed (a tenth of the input price for reads, a quarter more for writes).

Set a **monthly budget** there to be told when this month's spending nears and reaches it: in the status bar, as a message in the window and as a desktop notification. With **Stop automatic AI work when it is reached** on, scans keep collecting new items but stop scoring and analyzing them on their own until next month; the items wait under **Unfinished**, and anything you start yourself still runs. Without it the budget only warns.

Rough sizes, to estimate your own costs:

| Call | Input | Output | How often |
| ---- | ----- | ------ | --------- |
| Triage | about 1,000-2,500 tokens (prompt, profile, title, abstract) | a few hundred tokens | once per new item |
| Deep analysis | about 10,000-60,000 tokens for a typical paper (more with native PDF) | about 1,500-3,000 tokens | only for items you analyze |
| Question about an item | about the same input as a deep analysis, plus recent earlier questions; cached on Anthropic for follow-ups | a few hundred to 4,000 tokens | each question you ask in the reader |
| Lookup of related papers (opt-in) | one small triage-model call to propose search terms, then up to 15 titles and abstracts added to the question | as a question | only for questions you ask with the lookup switched on |
| Web search (opt-in, Anthropic only) | the pages the provider reads count as input tokens | as a question | up to 3 searches a question, about $0.01 each, only with web search switched on |
| Draft topic | a few thousand tokens | a few thousand tokens | when you create a topic |
| Citation graph scoring | one triage call per paper | one triage call per paper | up to 80 papers per graph, once per paper and topic; the graph shows an estimate while it runs |

Cost per call = input tokens × input price / 1,000,000 + output tokens × output price / 1,000,000.

Example: a topic with 6 sources that brings in 60 new items a day costs 60 triage calls a day. With a small model that is typically a few cents a day. If 5 of those items are deep-analyzed with a large model, that adds roughly as much again, or more for long PDFs.

Ways to keep costs down:

- Use precise keywords and **excluded keywords**: excluded items are dropped before any AI call.
- Lower **max results per source** and lengthen the scan interval for noisy topics.
- Keep **auto analyze** off, or set a high Value threshold.
- Use a local or cheaper provider for triage: **Settings → AI providers → Run the quick triage on**. Triage and citation graph scoring then run on that provider's triage model, while the active provider keeps deep analysis, questions and everything else.
- Try a topic with **Test topic** before saving it: it shows what a scan would find and what triaging it would cost.

Prices shown in Scout are estimates. Your provider's billing page is authoritative.

## What is sent

For triage: the topic description, reader profile, scoring criteria, and the item's title, authors, venue, date, source and abstract, plus the names of other sources that reported the same item (see [sources.md](sources.md#same-story-from-several-sources)), and the titles and one-line summaries of up to 8 items you marked useful and 8 you marked not relevant in that topic. For deep analysis: the same plus the document (PDF or extracted text). For a question about an item: the topic description and reader profile, the item's metadata, abstract, deep analysis and document, your question and the recent earlier questions and answers about that item. For drafting a topic: your one-sentence description and the list of available sources. For **Suggest improvements**: the topic's name, description, reader profile, keywords and excluded keywords, and the titles and summaries of up to 20 useful and 20 not relevant items. For a digest briefing: the topic description and reader profile and, for up to 30 items of the digest, their title, source, scores, read priority, TL;DR or one-liner, tags and up to two red flags. For a topic from a paper: the paper's title, authors, venue, year, OpenAlex keywords, citation count and abstract, and the list of available sources. For scoring a citation graph: the same as for triage, for each paper that is not yet an item of the topic. A PDF you open in Scout is read on your computer: only the title and abstract Scout read from it can reach a prompt (when OpenAlex doesn't know the paper or has no abstract for it), or its file name when Scout can't read a title; the whole PDF is sent only after you add it to a topic, for deep analysis and questions like any other document. Nothing else, and never your other keys. See [privacy.md](privacy.md).
