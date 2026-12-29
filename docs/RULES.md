# What gets listed: every rule, by source

Frog reads titles from five places. Each has its own rules for what a search,
a Trending list, a row on Home or a person's page may show, and no source is
held to another's. This page is all of them.

Whose rules apply goes by **where the facts on the card came from**, not by
whose id it has. An anime that is linked to TMDB but shown with AniList's
facts is judged by AniList's rules (`SearchItem::source` in
`backend/src/tmdb/models.rs`).

| Source       | Lists                          | How strict                                     |
| ------------ | ------------------------------ | ---------------------------------------------- |
| TMDB         | Films and shows                | Strict: anyone may add to it, so it holds junk |
| AniList      | Anime and manga                | Hardly any: it is looked after by hand         |
| Open Library | Books, when Hardcover has none | Strictest: anyone may add a record             |
| Hardcover    | Books, some graphic novels     | Medium                                         |
| Metron       | Comics                         | Hardly any: it is looked after by hand         |

## For every source

1. **What is in your library always shows**, whatever a rule says.
2. **No picture, no card.** A film or show may do with its wide picture; the
   rest need a cover.
3. **No pornography.** How it is recognised differs, and is said under each
   source.
4. A title hidden from lists still has its page, and opens from a link.

## TMDB (films and shows)

Numbers are in `backend/quality.json` under `film` and `show`; the code is
`judge_film` and `judge_show` in `backend/src/quality.rs` and `keep_screen`
in `backend/src/sift.rs`.

**Never listed**

- TMDB marks it adult, or marks it a video release.
- An explicit word in its name, original name or description ("hentai",
  "softcore", Japanese adult-video words, and so on).
- A risqué word ("erotic", "nude", "sexy", and so on) when it has fewer than
  20 votes. With 20 or more, people know it and it stays: _Sex Education_.

**Both films and shows need**

- A poster, a genre and a date.
- An English description, unless you typed its exact name.
- 15 votes, or 3 when you typed its exact name.
- If it is not out yet, or came out in the last 60 days: no votes needed, but
  a TMDB popularity of 4 or more, or being part of a collection.

**Films are also hidden when**

- They run under 40 minutes.
- TMDB tags them short film, music video, making of, behind the scenes,
  featurette, student film, concert film or concert.
- Neither counts once a film has 200 votes.

**Shows are also hidden when**

- They are news, talk shows or video series, unless you typed the exact name
  (_The Daily Show_).
- They are reality shows with fewer than 60 votes.
- Their episodes run under 5 minutes, unless it is an anime.
- They have no episodes.

**Uploads are hidden**: with fewer than 20 votes, a name or description that
says YouTube, vlog, TikTok, gameplay, podcast, fan film, student film, home
video and the like; and a title with no votes and no description, or almost no
votes and no popularity, unless it is this year's or later.

**In a list**: two entries with the same name, kind and year become one, the
one with more votes.

## AniList (anime and manga)

**AniList comes first.** Every manga and light novel it has is listed from
AniList alone. Another source's record of the same work is left out of
search, opens as AniList's, and one kept from before is joined to it, with
what people read (`backend/src/anilist/theirs.rs`). It is the same work when
one of AniList's names for it, its other names among them, is the record's
own, printing words aside, and they share a maker. _Monster: Perfect
Edition_ is AniList's _Monster_; Walter Dean Myers' _Monster_ is a book. Other sources
only add to AniList's page: volumes and printings from Hardcover, and which
chapters a volume holds from Wikipedia.

`judge_anilist` in `backend/src/quality.rs`; `anilist` in `quality.json`.

- Not adult, by AniList's own mark. Its names and descriptions are not
  searched for words: _The Hentai Prince and the Stony Cat_ is a school
  comedy.
- It has a cover.
- It is not a music video.

That is all. How many people follow a title is not asked. It only decides the
order.

**Light novels** are AniList's too, and are listed in two places only:

- In Books, above Hardcover's and Open Library's. One with fewer than 500
  followers, or whose name answers what you typed less well than a book's
  does, is ranked among the books instead (Kuji Furumiya's _Babel_ stands
  under R. F. Kuang's). Another source's record of the same light novel gives
  its place to AniList's.
- On the page of the manga or anime AniList ties them to, and of another light
  novel. A light novel's own page also shows its manga and anime.

They are never in Manga, Anime, Films and shows, trending, or a manga's
More like this.

**In a manga search**: only titles whose name or other names answer what you
typed, since AniList also answers by description.

## Open Library (books)

Asked when Hardcover has nothing, fails or is slow. `judge` in
`backend/src/literature.rs`, which has every word list and the reason for
each; `keep_book` in `backend/src/sift.rs`; `openlibrary` in `quality.json`.

**A book needs** a cover, an author and an English edition (or a name in the
Latin alphabet when no language is given).

**Left out for what it is**

- Not a book: a DVD, calendar, map, game or sheet music.
- Colouring books, workbooks, puzzle books, blank journals and planners.
- Sets: box sets, "Books 1-3", two books in one name.
- Summaries and study guides: CliffsNotes, SparkNotes, "Summary of …".
- Test preparation: SAT, GRE and the like, and the houses that print only
  those.
- Textbooks, unless also filed as fiction, drama or poetry (_Hamlet_ is).
- Government documents.
- Manga and light novels, which are AniList's, and comics, which are
  Metron's: by subject, or by a house that prints only those.

**Left out for being a poor record**

- With fewer than 50 readers: conference proceedings, catalogues and
  periodicals.
- A name that starts with a stray sign, or with how the book is bound
  ("Paperback - The Silent Patient").
- Self-published, with fewer than 50 readers and fewer than 5 ratings; or
  with 40 editions or more and fewer readers than editions.
- Fewer than 2 readers, no rating and fewer than 3 editions, unless you typed
  its exact name.
- Adult, by the same words as TMDB's, with ratings in place of votes.

## Hardcover (books and some graphic novels)

`as_item` in `backend/src/hardcover.rs`, `backend/src/hardcover/forms.rs`;
`hardcover` in `quality.json`.

**A book needs** a cover and an author.

**Left out for what it is**

- The same kinds of book as above, by the same words: activity books, sets,
  study guides, test preparation, textbooks. None of Open Library's rules
  about poor records apply here.
- Several books in one, by Hardcover's own mark.
- Audio dramas and full-cast recordings.
- Someone's summary of a book.
- Fewer than 2 readers and no rating, unless you typed its exact name.
- Adult, by the same words as TMDB's, with ratings in place of votes.

**Left out of Books because it belongs elsewhere**

- Graphic novels and light novels, by Hardcover's category.
- Manga, by its genres and series; comics, by a penciller, inker, colourist
  or letterer in the credits, an issue number in the name ("Watchmen #4") or
  a series named as a comic's printing.
- A novel made from a manga is AniList's when AniList has it, and a book when
  it does not.

**In a search**

- Every word typed has to be in the name, author or series, or be a near
  spelling of one.
- With fewer than 50 readers, a book goes when another that answers as well
  has 500 times as many, unless you typed its whole name.

**On a comic's page**, a single issue is never listed as a volume. Where
Hardcover numbers a comic's series by issue (_Watchmen_), its collected books
are counted in order instead.

**In Comics**, Hardcover fills in what Metron lacks: a graphic novel that is
whole in itself, or a series it has every volume of in English. Never one that
is a manga of AniList's.

**On a manga's page** (`backend/src/hardcover/places.rs`, `volumes.rs`)

- The series is the manga's: it goes by one of AniList's names for it, by
  the same maker, and holds pictures. A light novel's page holds the novels
  and never the manga's volumes. One longer than the manga by more than half
  is another work's.
- A series that counts as many books as the manga has volumes is the manga's
  own ("Dragon Ball (42 Books)").
- A manga or light novel of one volume is the book of its name by its maker,
  one filed as a comic or a novel before one nobody filed.
- Of several series of one manga, the one with most volumes in English
  stands, and takes from the others the volumes it lacks.
- A few volumes that only came out abroad, or one out of the middle, are not
  a row.
- A name that ends in "Edition" after the manga's is another printing
  ("Death Note: Black Edition").
- A manga of one volume lists that one; what follows it in its series is a
  work of its own.
- A plain book before or between a manga's volumes is a novel, not a volume.
- Fewer books than AniList counts, each as much thicker, are a printing of
  their own (_Fist of the North Star_ in eighteen), not a row with holes.
- One book for each volume: an English one first, then one that is not
  another printing's, then one with a cover, then the most read.
- The cover is an English edition's where there is one.
- A printing lists only what came out in English. A volume that is not out
  yet waits for its day.
- A volume Hardcover has no cover for, or does not have, is listed by its
  name, so the row has no holes.

## Metron (comics)

`backend/src/metron/shape.rs`.

- It has a cover.
- One card per series, never per issue.
- The series has at least one issue.
- Not a collected edition (trade paperback, hardcover, omnibus, digital
  chapter): those are listed as volumes on the comic's own page.
- No explicit word in its name.

Metron counts no readers, so nothing is asked of how known a comic is. A
longer run ranks higher.

A series under a manga's name is read for who made it, and is left to AniList
when it is that manga (_Lone Wolf and Cub_). Marvel's _Emma_ stays.

## Any book search, whichever source answered

These compare the books in one list with each other
(`literature::screen`, `books_without_…` in `quality.rs`):

- One card per book: the same name and author is one, the most read stays.
- Sets, tie-ins and pieces of a listed book go: _Mistborn Trilogy_, the
  _Hunger Games_ cookbook, "Part One" of _The Way of Kings_.
- Books about a listed book, by someone else, go.
- A numbered volume or another printing of a listed manga or comic goes: it
  is on that title's own page.
- A book that only shares a manga's name goes when that manga has 500
  followers or more (2,000 for a one-shot), unless the book has 100 readers
  or more, or is over five years older.

## Where sources work together

These bring two sources onto one page. None of them hides anything:

- A manga's page lists its volumes with **Hardcover's** covers, and which
  chapters each holds from **Wikipedia**.
- A comic's page lists its collected volumes from **Metron**, **Hardcover**
  and **Open Library**, each filling in what the one before lacks.
- An anime linked to **TMDB** opens as TMDB's title, with **AniList's** score
  and air times.
- Other shows take their air times from **TVmaze**.
- Films, shows, books and manga made from one another are linked through
  **Wikidata** and **AniList**.
- Scores from other sites come from **MDBList** and **AniList**.

## Changing a rule

The numbers for films and shows are in `backend/quality.json`, and so is what
AniList leaves out. Word lists are in `backend/src/literature.rs` and
`backend/src/sift.rs`. A title Frog already keeps has its verdict stored
(`title.quality_tier`), so a changed rule also needs a migration that clears
the verdicts it touches; the worker then judges those again
(`202612242200_anilist_verdicts.sql` is one). Change this page with it.
