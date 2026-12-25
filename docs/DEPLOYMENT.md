# Deployment

How to put the app online for free, and how to look after it. The backend runs on Render and the frontend on Vercel. See the [architecture](ARCHITECTURE.md#branches-and-deployment) for why.

The app is at https://whereismybus-app.vercel.app and the backend at https://whereismybus-srcw.onrender.com.

Vercel reads its settings from [frontend/vercel.json](../frontend/vercel.json). Render reads [render.yaml](../render.yaml) only for a service created as a Blueprint. The current one was [created by hand](#render-without-a-blueprint), so change its settings in the Render dashboard and keep the file in step. No tokens are stored in GitHub.

## First release

Each site needs the other's address, so do these in order.

1. **Merge** the pull request from `dev` to `main`, using "Create a merge commit".
2. **Backend.** In the [Render dashboard](https://dashboard.render.com), sign in with GitHub and give Render access to this repository only. Choose **New > Blueprint** and pick the repository. When asked for `ALLOWED_ORIGINS`, enter `https://example.com` for now. The first build takes several minutes.
3. Open the service and copy its address, such as `https://miway-route90-api.onrender.com`. Adding `/api/health/live` to it should show `{"status":"ok"}`.
4. **Frontend.** In [Vercel](https://vercel.com/new), sign in with GitHub, give it access to this repository only, and import it. Set **Root Directory** to `frontend`. Add an environment variable `VITE_API_URL` with the address from step 3, with no slash at the end. Deploy.
5. Copy the frontend's main address from its project page, not the longer address of a single deployment.
6. **Connect them.** In Render, open the service's **Environment** page and set `ALLOWED_ORIGINS` to the address from step 5, with no slash at the end. Save and redeploy.
7. Open the frontend. It should show "Live" in the header.

## Render without a Blueprint

**New > Web Service** also works, but only after the code is on `main`. Set these by hand:

| Setting | Value |
|---|---|
| Language | Docker |
| Branch | `main` |
| Region | Ohio |
| Root Directory | `backend` |
| Dockerfile Path | `./Dockerfile` |
| Docker Build Context Directory | `.` |
| Compute | Free |
| Health Check Path | `/api/health/live` |
| Auto-Deploy | On Commit |
| `ALLOWED_ORIGINS` | As in the steps above |

Render shows a fixed `backend/` in front of the two Docker paths. Don't type it again. The error `failed to read dockerfile: open backend: not a regular file` means the Dockerfile path points to the folder.

## Uptime monitor

Render's free servers sleep after 15 minutes without a visit and take about a minute to wake. A monitor keeps the server awake and reports problems.

In [UptimeRobot](https://uptimerobot.com), add an HTTP monitor for the backend's `/api/health`, every 5 or 10 minutes, with email alerts. Don't use 15 minutes or more.

Render includes 750 free hours a month, and one server that never sleeps uses at most 744. A second always-on free service in the same workspace would go over, and Render would then stop both until the next month.

## Later releases

Merge `dev` into `main`. Each host deploys only if its own folder changed.

## Rollback

- **Render:** open the service's **Events** or **Deploys** page and roll back to an earlier deploy. This turns off automatic deploys, so turn them on again after the fix.
- **Vercel:** open **Deployments**, choose an earlier one and select **Instant Rollback**. New releases don't go live until you promote one.

Then revert the change through `dev`.

## Install on an iPhone

1. Open the frontend in Safari.
2. Open the Share menu and choose **Add to Home Screen**.
3. Open it from the Home Screen, then choose your stops. The installed app and Safari keep separate storage.
