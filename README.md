# TallyMC

TallyMC keeps track of what your Minecraft projects earn and how often they're downloaded on Modrinth and CurseForge, plus what supporters send through Ko-fi and GitHub Sponsors. It checks every source each hour, keeps the history in Postgres and shows it on a dashboard.

If you ran ModRevenueTracker, point TallyMC at the same database. On its first start it imports the balance history ModRevenueTracker saved.

## What it shows

- Overview: earnings this month and what the month is on pace for, money waiting to be paid out, all-time earnings, and daily earnings and downloads for each platform. Every figure is compared with the period before it. If Ko-fi or GitHub Sponsors is set up, their payments count toward the totals, and a Supporters list shows the latest ones and how many people pay every month.
- Projects: one row per project, even when it's on both platforms. Shows downloads and their change, Modrinth earnings, earnings per 1,000 downloads, followers and the latest release. Each project has its own page with the same charts.
- Audience: the Minecraft versions, loaders, launchers and countries your downloads come from. On Modrinth it also shows why people downloaded (on its own, as a dependency, in a modpack, or as an update) and which projects pulled yours in as a dependency. Versions that get less than 2% of downloads are flagged, since they're the cheapest to stop building.
- Releases: downloads per day in the week before and after each release, and how much a typical release moves them.

The first Modrinth check pulls in up to about three years of daily history. CurseForge only reports running totals, so its daily numbers start on the day you set TallyMC up.

## Running it

```bash
cp .env.example .env   # then fill it in
docker compose up -d
```

The dashboard is at <http://localhost:8080>. It's only published on localhost; put a reverse proxy in front of it to reach it from elsewhere.

### What to put in `.env`

| Variable | What it's for |
| --- | --- |
| `TALLYMC_PASSWORD` | The dashboard password. |
| `MODRINTH_TOKEN` | A [personal access token](https://modrinth.com/settings/pats) with Read user data, Read projects, Read versions, Read analytics and Read payouts. If you'd rather leave out Read user data, set `MODRINTH_USER` to your username. Without Read payouts you still get downloads and views, but no earnings. |
| `CURSEFORGE_API_KEY` | An API key from the [CurseForge for Studios console](https://console.curseforge.com), for project and file downloads. The upload token in your CurseForge account settings is a different kind of token and won't work. |
| `CURSEFORGE_AUTHOR_ID` or `CURSEFORGE_PROJECT_IDS` | Which CurseForge projects to track. |
| `CURSEFORGE_COOKIE` | Your authors.curseforge.com cookies, for your reward points. Sign in there, open DevTools, pick any request to `authors.curseforge.com/_api/` in the Network tab, and copy its whole `Cookie` request header. The sign-in cookie is called `SiteUserToken`, so `SiteUserToken=<value>` should be enough. A bare value is sent as the older `cf_auth` cookie. The cookies expire now and then, and the dashboard tells you when they have. |
| `KOFI_VERIFICATION_TOKEN` | The token on Ko-fi's [webhooks page](https://ko-fi.com/manage/webhooks). Set the webhook URL there to `https://<your TallyMC address>/api/hooks/kofi`. |
| `GITHUB_SPONSORS_TOKEN` | A classic GitHub personal access token with the `read:user` and `read:org` scopes. GitHub needs `read:org` to show which organizations sponsor you. |

Every source is optional. `.env.example` lists the rest, such as how often to check and how much a CurseForge point is worth.

On Modrinth, TallyMC only counts projects your account owns. Projects that belong to an organization you're in are left out unless you name the organization in `MODRINTH_ORGANIZATIONS`.

If a project's slug is different on each platform, list them in `TALLYMC_LINKS` so they show up as one project:

```
TALLYMC_LINKS=bettergamma=better-gamma|bettergamma-fabric
```

## Public stats

Set `TALLYMC_PUBLIC_STATS=true` to let a website show your download numbers. `/api/public/stats` lists every project with its total downloads, downloads in the last 30 days, followers, latest version and a link for each platform. `/api/public/stats/<slug>` returns a single project. Any site can fetch them without signing in. Earnings, supporters and audience details are left out. TallyMC rebuilds them at most every five minutes.

If the dashboard sits behind a sign-in or a private network, `/api/public/` and `/api/hooks/` are the only paths that need to be reachable from the internet.

## How the numbers are worked out

- Modrinth downloads, views and earnings come from its analytics API, already split by day. TallyMC fetches the last two weeks again on every check, because Modrinth fills in earnings a day or two late.
- CurseForge downloads are the growth in each project's and file's total since the previous check. When a file supports several game versions or loaders, its new downloads are split evenly between them.
- CurseForge earnings are the growth in your points balance, at $0.05 a point by default. A drop means you redeemed points, so drops are ignored. CurseForge doesn't split points by project, so per-project earnings are Modrinth only.
- Ko-fi payments arrive through the webhook as they happen. Supporters' names and messages are only kept when they made them public, and their email addresses are never kept. Only US dollar payments count toward totals.
- GitHub doesn't list individual sponsor charges, so TallyMC works them out from your sponsorship history: one-time sponsorships on the day they start, monthly ones on the same date each month until they're cancelled. Single days can be off by the sponsor's billing date, but monthly totals match. The all-time figure comes straight from GitHub. What GitHub will pay you next counts as waiting to be paid out.
- Earnings per 1,000 downloads only use Modrinth and CurseForge earnings, since supporters don't pay per download.

## Developing

You need Rust, Node 24 with pnpm, and a Postgres database.

```bash
cd dashboard && pnpm install && pnpm build && cd ..
DATABASE_URL=postgres://... TALLYMC_PASSWORD=dev TALLYMC_SECURE_COOKIES=false cargo run
```

`pnpm dev` in `dashboard/` serves the dashboard with live reload and sends `/api` to the server on port 8080.

The dashboard uses [Defign](https://github.com/Deftu/Defign), Deftu's design system. It isn't on npm, so a built copy lives in `dashboard/vendor/defign`. After rebuilding Defign, run `pnpm run sync:defign` to bring the new CSS in.

## License

[LGPL-3.0](LICENSE.md)
