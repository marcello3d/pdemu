// Cloudflare looks for a file first, and asks here only when there is none. pdemu lived under OLD until December 2026, and its
// links go on to the same page at the new address. Saved games stay, as they belong to the whole host.
const OLD = "/scratch/pdemu", NEW = "/projects/2026/pdemu";
export default {
  fetch(request) {
    const url = new URL(request.url), p = url.pathname;
    if (p === OLD || p.startsWith(OLD + "/")) { url.pathname = NEW + (p.slice(OLD.length) || "/"); return Response.redirect(url.href, 302); }
    return new Response("Not found", { status: 404 });
  },
};
