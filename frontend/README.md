# ruspk web UI

A single-page application built with Vite, React and Tailwind CSS. ruspk serves
the result of `npm run build` itself, see "Web UI" in the main README.

```sh
npm install
npm run dev    # http://localhost:3000, API calls go to http://127.0.0.1:8080
npm run lint
npm run build
```

Set `RUSPK_URL` in `.env.local` to develop against another ruspk server.
