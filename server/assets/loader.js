/* Prep50 affiliate store: the loader.
 *
 * An affiliate's host keeps one tiny page:
 *
 *   <div id="prep50-store"></div>
 *   <script src="https://<bucket>/prep50/affiliates/v1/loader.js" data-site="nanyalove" async></script>
 *
 * Everything else comes from the bucket (static files), never from the API:
 * the published page data for the site, this loader, and the page script and
 * style. If the bucket can't be reached the last copy this browser saw is
 * used, so a visitor still sees the store when the API is down. Only placing
 * an order needs the API, and the page falls back to WhatsApp for that.
 */
(function () {
	"use strict";
	var script = document.currentScript;
	if (!script) {
		var all = document.getElementsByTagName("script");
		for (var i = all.length - 1; i >= 0; i--) {
			if (/affiliates\/v1\/loader\.js/.test(all[i].src)) { script = all[i]; break; }
		}
	}
	if (!script) return;

	var base = script.src.replace(/[^\/]*$/, "");              // .../affiliates/v1/
	var root = base.replace(/v1\/$/, "");                       // .../affiliates/
	var targetId = script.getAttribute("data-target") || "prep50-store";
	var slug = (script.getAttribute("data-site") || "").toLowerCase();
	var mount = document.getElementById(targetId);
	if (!mount) {
		mount = document.createElement("div");
		mount.id = targetId;
		script.parentNode.insertBefore(mount, script);
	}

	function get(url, ok, bad, ms) {
		var x = new XMLHttpRequest();
		var done = false;
		function finish(f, v) { if (!done) { done = true; f(v); } }
		x.open("GET", url, true);
		x.timeout = ms || 8000;
		x.onload = function () {
			if (x.status >= 200 && x.status < 300) {
				try { finish(ok, JSON.parse(x.responseText)); } catch (e) { finish(bad); }
			} else { finish(bad); }
		};
		x.onerror = x.ontimeout = function () { finish(bad); };
		x.send();
	}

	function cacheGet(key) { try { return JSON.parse(localStorage.getItem(key)); } catch (e) { return null; } }
	function cachePut(key, v) { try { localStorage.setItem(key, JSON.stringify(v)); } catch (e) { /* private mode */ } }

	function addCss(href) {
		var l = document.createElement("link");
		l.rel = "stylesheet"; l.href = href;
		document.head.appendChild(l);
	}
	function addJs(src, cb) {
		var s = document.createElement("script");
		s.src = src; s.async = true; s.onload = cb;
		s.onerror = function () { unavailable(); };
		document.head.appendChild(s);
	}
	function unavailable() {
		if (mount.getAttribute("data-p50") === "ready") return;
		/* The host's own stub may carry a fallback (a phone number): keep it. */
		if (mount.children.length) return;
		mount.innerHTML = "";
		var p = document.createElement("p");
		p.style.cssText = "font:16px/1.5 system-ui,sans-serif;text-align:center;padding:48px 16px;color:#444";
		p.textContent = "This page couldn't be loaded. Please try again in a moment.";
		mount.appendChild(p);
	}

	/* The page script and style start downloading at once, in step with the store's data, instead of after it:
	 * a visitor far from the bucket pays one round trip for all three instead of three in a row. */
	var cssUrl = "";
	var storeWaiters = [];
	var storeStarted = false;
	function loadStore(version) {
		if (storeStarted) return;
		storeStarted = true;
		var v = version ? "?v=" + encodeURIComponent(version) : "";
		cssUrl = base + "store.css" + v;
		var pre = document.createElement("link");
		pre.rel = "preload"; pre.as = "style"; pre.href = cssUrl;
		document.head.appendChild(pre);
		addJs(base + "store.js" + v, function () {
			var w = storeWaiters.splice(0);
			for (var i = 0; i < w.length; i++) w[i]();
		});
	}
	function whenStore(cb) { if (window.Prep50Store) cb(); else storeWaiters.push(cb); }

	function show(site, fromCache) {
		whenStore(function () {
			if (mount.getAttribute("data-p50") === "ready") return;
			window.Prep50Store.mount(mount, site, { cached: !!fromCache, css: cssUrl });
			mount.setAttribute("data-p50", "ready");
		});
	}

	function withSlug(cb) {
		if (slug) return cb(slug);
		// No data-site: find this host in the published host list.
		var host = location.hostname.toLowerCase().replace(/^www\./, "");
		var hk = "p50.hosts";
		get(root + "hosts.json", function (map) { cachePut(hk, map); cb(map[host] || ""); },
			function () { var m = cacheGet(hk); cb(m ? (m[host] || "") : ""); });
	}

	/* A copy this browser saw in the last week is drawn at once while a fresh one is fetched for next time, so a
	 * returning visitor never waits on the bucket. Prices on the form are only a guide: the order is priced by the server. */
	var FRESH_MS = 7 * 24 * 3600 * 1000;
	withSlug(function (s) {
		if (!s) return unavailable();
		var key = "p50.site." + s;
		var url = root + "sites/" + encodeURIComponent(s) + ".json";
		var entry = cacheGet(key);
		var saved = entry && entry.site ? entry : null;                 // { at, site }
		var old = saved ? saved.site : (entry && entry.slug ? entry : null);   // an older copy, kept as a fallback
		if (saved && Date.now() - saved.at < FRESH_MS) {
			loadStore(saved.site.assets);
			show(saved.site, false);
			get(url, function (site) { cachePut(key, { at: Date.now(), site: site }); }, function () { /* next time */ });
			return;
		}
		loadStore("");
		get(url,
			function (site) { cachePut(key, { at: Date.now(), site: site }); show(site, false); },
			function () { if (old) show(old, true); else unavailable(); });
	});
})();
