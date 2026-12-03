# Vortex Remote

The relay and the phone app for Vortex's remote control. Design: `docs/ARCHITECTURE.md`, section 21.

You run your own relay on your own Cloudflare account; the free plan is enough. The relay only passes
encrypted frames between Vortex and your phone and cannot read them.

## Hosting for everyone (maintainers)

Vortex uses one relay for everybody unless a user picks their own. Deploy it once to your Cloudflare account and
put its address in `DEFAULT_RELAY` in `crates/vortex-remote/src/store.rs`:

```sh
cd web && npm install && npx wrangler login && npm run deploy
```

Messages are end-to-end encrypted, so the relay cannot read them, but it serves the phone app that reads the
pairing key: treat the account like the one that signs releases. The free plan's daily Durable Object quota is
shared by every user.

## Set up (for your own relay)

You need a Cloudflare account (the free plan is enough) and Node.js. In Vortex, click the phone button at the
bottom of the activity bar and choose **Deploy to my Cloudflare account**. Vortex carries the relay's files, so
you do not need this repository. It runs Cloudflare's `wrangler` in a terminal you can see: sign in in your
browser if it asks, and answer its questions the first time. When it is done, Vortex takes the address itself,
turns remote control on, and you choose **Create invitation**, then scan the code with your phone (from inside the phone app, or with its camera), or copy its link (**Show code**, **Copy link**) and paste it under **Enter link manually** in the phone app. The code is an invitation that lasts five minutes: the phone asks to pair, Vortex shows who asks and six digits that the phone shows too, and when you choose **Allow** the phone is handed a pairing made then. A copied code is worth nothing once it has been used or has run out.

The first run downloads `wrangler`, so allow a minute. When a new Vortex carries a newer phone app, the dialog
offers **Update the relay**, the same one click.

If you would rather deploy by hand from a clone of this repository:

```sh
cd web
npm install
npx wrangler login
npm run deploy
```

then paste the address it prints under **I already have a relay**.

Whoever you allow can follow your sessions and answer their permission requests. Allow only the phone in your hand, whose
code matches. **Unpair** in the same dialog revokes it.

The relay address is kept by Vortex alone (not in settings files), so a project you open cannot change
where the code points.

## Develop

```sh
npm run dev      # the relay and the app on http://localhost:8787
node scripts/desktop.mjs   # plays Vortex: prints a pairing link and sends sample sessions
npm run check    # types and tests
```

`cargo test -p vortex-remote -- --ignored` runs Vortex's end against a relay from `npm run dev`, with
a phone in node (`scripts/phone.mjs`).
