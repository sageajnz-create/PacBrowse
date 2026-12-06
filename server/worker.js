// PacBrowse Global Leaderboard Worker (Cloudflare Workers + KV)
// Bind a KV namespace named `PACBROWSE_KV` in wrangler.toml.

const CORS = {
  "Access-Control-Allow-Origin": "*",
  "Access-Control-Allow-Methods": "GET, POST, OPTIONS",
  "Access-Control-Allow-Headers": "Content-Type",
};

function json(data, status = 200) {
  return new Response(JSON.stringify(data), {
    status,
    headers: { "Content-Type": "application/json", ...CORS },
  });
}

function cleanUsername(raw) {
  return String(raw || "")
    .trim()
    .replace(/[^a-zA-Z0-9_-]/g, "")
    .slice(0, 20);
}

function cleanGame(raw) {
  const g = String(raw || "pacman").trim().toLowerCase();
  return g === "invaders" || g === "chess" ? g : "pacman";
}

function kvKeyForGame(game) {
  if (game === "invaders") return "leaderboard_invaders_v1";
  if (game === "chess") return "leaderboard_chess_v1";
  return "leaderboard_v1";
}

export default {
  async fetch(request, env) {
    if (request.method === "OPTIONS") {
      return new Response(null, { status: 204, headers: CORS });
    }

    const url = new URL(request.url);

    // GET /leaderboard?game=pacman|invaders|chess -> top 20 worldwide scores
    if (request.method === "GET" && url.pathname === "/leaderboard") {
      const game = cleanGame(url.searchParams.get("game"));
      const raw = await env.PACBROWSE_KV.get(kvKeyForGame(game));
      const leaderboard = raw ? JSON.parse(raw) : [];
      return json({ game, leaderboard });
    }

    // POST /claim -> claim a unique global username bound to player_id
    if (request.method === "POST" && url.pathname === "/claim") {
      const body = await request.json().catch(() => ({}));
      const playerId = String(body.player_id || "").trim();
      const username = cleanUsername(body.username);
      if (!playerId || username.length < 2) {
        return json({ error: "Invalid player_id or username (min 2 chars)" }, 400);
      }

      const key = `user:${username.toLowerCase()}`;
      const existing = await env.PACBROWSE_KV.get(key);
      if (existing && existing !== playerId) {
        return json({ error: "Username already claimed by another player" }, 409);
      }
      await env.PACBROWSE_KV.put(key, playerId);
      return json({ ok: true, username });
    }

    // POST /score -> submit a high score for a claimed username
    if (request.method === "POST" && url.pathname === "/score") {
      const body = await request.json().catch(() => ({}));
      const game = cleanGame(body.game || url.searchParams.get("game"));
      const kvKey = kvKeyForGame(game);
      const playerId = String(body.player_id || "").trim();
      const username = cleanUsername(body.username);
      const score = Number(body.score || 0);
      const level = Number(body.level || 1);

      if (!playerId || username.length < 2 || !Number.isFinite(score) || score <= 0) {
        return json({ error: "Invalid score payload" }, 400);
      }

      const key = `user:${username.toLowerCase()}`;
      const owner = await env.PACBROWSE_KV.get(key);
      if (owner && owner !== playerId) {
        return json({ error: "Username is owned by another player" }, 403);
      }
      if (!owner) {
        await env.PACBROWSE_KV.put(key, playerId);
      }

      const raw = await env.PACBROWSE_KV.get(kvKey);
      let lb = raw ? JSON.parse(raw) : [];
      const idx = lb.findIndex((e) => e.player_id === playerId);
      if (idx >= 0) {
        if (score > lb[idx].score) {
          lb[idx] = {
            player_id: playerId,
            username,
            score,
            level: Math.max(lb[idx].level || 1, level),
            updated_at: new Date().toISOString(),
          };
        }
      } else {
        lb.push({
          player_id: playerId,
          username,
          score,
          level,
          updated_at: new Date().toISOString(),
        });
      }

      lb.sort((a, b) => b.score - a.score);
      lb = lb.slice(0, 20);
      await env.PACBROWSE_KV.put(kvKey, JSON.stringify(lb));
      return json({ ok: true, game, leaderboard: lb });
    }

    return json({ error: "Not found" }, 404);
  },
};
