# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

## Users
Students and researchers who need to check a claim or look into a question, often with longer questions, papers and citations.

## Product Purpose
HEINJI?! answers questions and fact-checks claims with sources attached to each statement. Success means the reader can see which source supports which sentence and open it.

## Operating Context
Runs on the user's own computer from `start.bat`, in a browser. Has Fact-check and Research modes, and several saved chats.

## Capabilities and Constraints
- Rust server, plain HTML, CSS and JavaScript, no frontend dependencies. Must stay light and fast.
- Uses Gemini Flash. Evidence comes from Google Search when the key allows it, otherwise from Wikipedia, Europe PMC, DOAJ, ERIC, MedlinePlus and the World Bank.
- Verdicts: True, Mostly true, Mixed, Mostly false, False, Unproven.
- An answer with no cited source must say so.
- Chats are kept in the browser.

## Brand Commitments
- The name is HEINJI?!, from the surprised Hindi "hain ji?!" ("wait, what?!").
- The name's surprise should show in the look, icons and wording.

## Product Principles
1. Evidence comes first: sources and the sentences they support are the centre of the page.
2. Never look more certain than the evidence.
3. Personality lives in the reaction, never in the facts.
4. Stay fast.
