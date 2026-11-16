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

	function start(site, fromCache) {
		var v = site.assets ? "?v=" + encodeURIComponent(site.assets) : "";
		addJs(base + "store.js" + v, function () {
			if (window.Prep50Store) {
				window.Prep50Store.mount(mount, site, { cached: !!fromCache, css: base + "store.css" + v });
				mount.setAttribute("data-p50", "ready");
			} else { unavailable(); }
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

	withSlug(function (s) {
		if (!s) return unavailable();
		var key = "p50.site." + s;
		get(root + "sites/" + encodeURIComponent(s) + ".json",
			function (site) { cachePut(key, site); start(site, false); },
			function () {
				var c = cacheGet(key);
				if (c) start(c, true); else unavailable();
			});
	});
})();
