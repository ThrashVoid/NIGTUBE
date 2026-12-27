# Making Google sign-in work for everyone

SkewPlay's YouTube Music features (Home, search, playlists, playback) use each person's own
browser-session connection and need nothing from Google Cloud. This guide is only for the
optional **Google sign-in** (YouTube Data API search and playlists).

Only the owner of the Google Cloud project can do steps 1–6: they need your Google login.
Everything that could be prepared in advance is already done (see "Prepared for you").

## Prepared for you

| Item | Where |
|---|---|
| Public homepage | `https://nigtube-thrash-prxs-projects.vercel.app/` |
| Privacy policy (incl. Google Limited Use statement) | `https://nigtube-thrash-prxs-projects.vercel.app/privacy` |
| Terms of service | `https://nigtube-thrash-prxs-projects.vercel.app/terms` |
| App requests only one scope | `https://www.googleapis.com/auth/youtube.readonly` |
| Builds without a client file no longer show a broken sign-in button | branch `claude/speed-and-ui` |
| Scope justification and demo-video script | below |

## 1. Create the OAuth client (5 minutes)

1. Go to https://console.cloud.google.com/ and select (or create) the SkewPlay project.
2. **APIs & Services → Library →** enable **YouTube Data API v3**.
3. **APIs & Services → Credentials → Create credentials → OAuth client ID**.
   Application type: **Desktop app**. Name: `SkewPlay desktop`.
4. Click **Download JSON**. Rename it to `oauth-client.json` and put it in the root of the
   `nigtube` repo on your PC (it is gitignored; never commit it).
   For a desktop app the client ID is embedded in the `.exe`; Google treats desktop clients
   as public, so this is normal and safe.
5. Rebuild: `cargo build --release`. The build prints a warning if the file is missing or invalid.

At this point sign-in works for you and up to 100 test users you add under
**OAuth consent screen → Audience → Test users** (Testing mode; sign-ins expire after 7 days).

## 2. Fill in the consent screen (Google Auth Platform → Branding)

- App name: see "Name" below.
- User support email: your address.
- App logo: optional (adding one triggers logo review; you can skip it).
- Application home page: `https://nigtube-thrash-prxs-projects.vercel.app/`
- Privacy policy: `https://nigtube-thrash-prxs-projects.vercel.app/privacy`
- Terms of service: `https://nigtube-thrash-prxs-projects.vercel.app/terms`
- Authorized domains: the domain of nigtube-thrash-prxs-projects.vercel.app.
- Developer contact: your address.

## 3. Verify the domain

Google requires the home page domain to be verified in Google Search Console by the same
account that owns the Cloud project: https://search.google.com/search-console → Add property.
If the site is on `*.vercel.app` and Google will not accept it as an authorized domain, add a
domain you own to the Vercel project (Vercel → Project → Settings → Domains) and verify that
instead. A custom domain is the reliable route.

## 4. Data access (scopes)

Google Auth Platform → **Data Access → Add or remove scopes** → add only
`.../auth/youtube.readonly` ("View your YouTube account").

**Justification text** (paste into the form):

> SkewPlay is a desktop music player for Windows. When the user chooses "Sign in with Google",
> the app uses youtube.readonly to search YouTube and list the user's own playlists so they can
> browse and play them inside the app. Data is requested directly from the user's computer and
> displayed locally; it is never sent to or stored on any server operated by the developer, and
> is not shared with third parties. A narrower scope is not available for listing a user's own
> playlists.

## 5. Demo video (required for sensitive scopes)

Upload as an **unlisted** YouTube video and paste the link. 2–3 minutes, screen recording:

1. Show the app name in the window title and the homepage URL in a browser.
2. In SkewPlay click the account card → **Sign in with Google**.
3. Show the full Google consent screen, with the **browser address bar visible** so the
   `client_id` in the URL can be read, and the app name and the "View your YouTube account" permission.
4. Approve; back in SkewPlay show playlists loading and a search returning results.
5. Show **Disconnect** and mention revocation at https://myaccount.google.com/permissions.

## 6. Publish and submit

**Audience → Publishing status → Publish app** (Testing → In production), then
**Verification Center → Submit for verification**. Reply to Google's emails promptly; review
usually takes days to a few weeks.

## Things that can block approval

- **Name.** Google's branding rules reject app names that resemble Google products. An app called
  "…TUBE" that requests YouTube access is likely to be flagged. Consider a distinct public app name on the
  consent screen (it can differ from the .exe name).
- **Quota.** All users share the project's default YouTube Data API quota of 10,000 units/day. A
  search costs 100 units, so about 100 searches a day across all users. More needs the
  YouTube API Services audit and quota-extension form:
  https://support.google.com/youtube/contact/yt_api_form
- **YouTube API Services policies** also apply (https://developers.google.com/youtube/terms/developer-policies):
  the privacy policy already links YouTube's Terms of Service and Google's Privacy Policy as they require.
