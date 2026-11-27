/* Prep50 affiliate store: draws one store from its published data (sites/<slug>.json).
 * The page is a theme: an HTML template with {{placeholders}} plus its CSS, drawn inside a shadow
 * root so it can't clash with the affiliate's own site. The order form is built in and takes the
 * order itself. Every value goes in as escaped text, and the template is scrubbed of scripts. */
(function () {
	"use strict";

	function h(tag, attrs, kids) {
		var el = document.createElement(tag);
		if (attrs) for (var k in attrs) {
			if (!Object.prototype.hasOwnProperty.call(attrs, k) || attrs[k] === null || attrs[k] === undefined || attrs[k] === false) continue;
			if (k === "text") el.textContent = attrs[k];
			else if (k.slice(0, 2) === "on") el.addEventListener(k.slice(2), attrs[k]);
			else el.setAttribute(k, attrs[k] === true ? "" : attrs[k]);
		}
		(kids || []).forEach(function (c) { if (c) el.appendChild(typeof c === "string" ? document.createTextNode(c) : c); });
		return el;
	}

	function naira(n) { return "₦" + String(Math.round(n)).replace(/\B(?=(\d{3})+(?!\d))/g, ","); }

	function waLink(site, text) {
		var n = site.contact.whatsapp;
		if (!n) return site.contact.group_link || "";
		return "https://wa.me/" + n + "?text=" + encodeURIComponent(text);
	}

	function pixel(id) {
		if (!id || window.fbq) return;
		/* Meta Pixel base code */
		(function (f, b, e, v, n, t, s) {
			if (f.fbq) return; n = f.fbq = function () { n.callMethod ? n.callMethod.apply(n, arguments) : n.queue.push(arguments); };
			if (!f._fbq) f._fbq = n; n.push = n; n.loaded = true; n.version = "2.0"; n.queue = [];
			t = b.createElement(e); t.async = true; t.src = v; s = b.getElementsByTagName(e)[0]; s.parentNode.insertBefore(t, s);
		})(window, document, "script", "https://connect.facebook.net/en_US/fbevents.js");
		window.fbq("init", id);
		window.fbq("track", "PageView");
	}

	/* ── The thank-you address ──
	 * Once an order is in, the page moves to /thank-you (no reload, so it can't fail on a host that has no such page)
	 * and shows the thank-you page there. Opening /thank-you directly (a reload, or a host with the same snippet on
	 * that path) shows it too. That address is what a Meta Pixel "page visited" rule or a URL-based conversion counts. */
	var THANKS_PATH = "/thank-you";
	function onThanksPage() { return /\/thank-you\/?$/i.test(location.pathname); }
	function saveOrder(order) { try { sessionStorage.setItem("p50.order", JSON.stringify(order)); } catch (e) { /* private mode: the page still works */ } }
	function savedOrder() { try { return JSON.parse(sessionStorage.getItem("p50.order") || "null"); } catch (e) { return null; } }
	/* A Lead is counted once per order, however often the thank-you page is shown. */
	function lead(order) {
		if (!window.fbq || !order || !order.ref) return;
		try {
			var key = "p50.lead." + order.ref;
			if (sessionStorage.getItem(key)) return;
			sessionStorage.setItem(key, "1");
		} catch (e) { /* count it anyway */ }
		window.fbq("track", "Lead", { value: order.amount, currency: "NGN" });
	}
	/* Moves the address to /thank-you and counts that as a page view (the pixel's own history tracking is switched
	 * off first, so it is counted once, here). */
	function goThanks() {
		try {
			if (window.fbq) window.fbq.disablePushState = true;
			if (history.pushState && !onThanksPage()) history.pushState({ p50: "thanks" }, "", THANKS_PATH);
			if (window.fbq) window.fbq("track", "PageView");
		} catch (e) { /* the address is a nicety: never break the thank-you page over it */ }
	}
	/* Back and forward between the store and /thank-you draw the right one. */
	function watchHistory(root, site, opts) {
		if (root.__p50history) return;
		root.__p50history = true;
		window.addEventListener("popstate", function () { mount(root, site, opts); });
	}

	function post(url, body, ok, bad) {
		var x = new XMLHttpRequest();
		x.open("POST", url, true);
		x.setRequestHeader("Content-Type", "application/json");
		x.timeout = 15000;
		x.onload = function () {
			var d = null;
			try { d = JSON.parse(x.responseText); } catch (e) { /* not JSON */ }
			if (x.status >= 200 && x.status < 300 && d && d.status === "success") ok(d.data);
			else bad({ network: false, message: d && d.error && d.error.message ? d.error.message : "Something went wrong. Please try again." });
		};
		x.onerror = x.ontimeout = function () { bad({ network: true }); };
		x.send(JSON.stringify(body));
	}


	/* ── The template language ──
	 *   {{name}}   {{#if name}}…{{else}}…{{/if}}   {{#each products}}…{{/each}}   {{order_form}}  */
	var TAG = /\{\{\s*(?:(#if|#each)\s+([a-z0-9_]+)|(\/if|\/each|else)|([a-z0-9_]+))\s*\}\}/g;

	function parse(src) {
		var re = new RegExp(TAG.source, "g");
		var root = { k: "root", nodes: [] };
		var stack = [root], last = 0, m;
		function list(b) { return b.k === "if" ? (b.inElse ? b.no : b.yes) : b.k === "each" ? b.body : b.nodes; }
		while ((m = re.exec(src))) {
			var top = stack[stack.length - 1];
			if (m.index > last) list(top).push({ k: "text", v: src.slice(last, m.index) });
			last = re.lastIndex;
			if (m[1] === "#if") { var i = { k: "if", name: m[2], yes: [], no: [], inElse: false }; list(top).push(i); stack.push(i); }
			else if (m[1] === "#each") { var e = { k: "each", name: m[2], body: [] }; list(top).push(e); stack.push(e); }
			else if (m[3] === "else") { if (top.k === "if") top.inElse = true; }
			else if (m[3]) { if (stack.length > 1) stack.pop(); }
			else list(top).push({ k: "var", name: m[4] });
		}
		if (last < src.length) list(stack[stack.length - 1]).push({ k: "text", v: src.slice(last) });
		return root.nodes;
	}

	function esc(v) {
		return String(v === null || v === undefined ? "" : v).replace(/[&<>"']/g, function (c) { return { "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]; });
	}
	function own(o, k) { return Object.prototype.hasOwnProperty.call(o, k); }
	function lookup(name, vars, item) { return item && own(item, name) ? item[name] : own(vars, name) ? vars[name] : ""; }
	function truthy(v) { return v !== "" && v !== null && v !== undefined && v !== 0 && v !== false; }

	function render(nodes, ctx, item) {
		var out = "";
		for (var i = 0; i < nodes.length; i++) {
			var n = nodes[i];
			if (n.k === "text") out += n.v;
			else if (n.k === "var") out += n.name === "order_form" ? '<div data-p50-slot="order-form"></div>' : esc(lookup(n.name, ctx.vars, item));
			else if (n.k === "if") out += render(truthy(lookup(n.name, ctx.vars, item)) ? n.yes : n.no, ctx, item);
			else if (n.k === "each") {
				for (var j = 0; j < ctx.products.length; j++) {
					var p = ctx.products[j];
					out += render(n.body, ctx, { code: p.code, name: p.name, exam: p.exam || "", books: p.books, price: p.price, price_text: p.price_text || naira(p.price), number: j + 1 });
				}
			}
		}
		return out;
	}

	/* A theme can't run code: drop scripts, frames, forms, event handlers and code-running links. */
	var BAD_TAGS = "script,iframe,frame,frameset,object,embed,applet,form,link,meta,base,style,input,textarea,select";
	function scrub(html) {
		var t = document.createElement("template");
		t.innerHTML = html;
		var bad = t.content.querySelectorAll(BAD_TAGS);
		for (var i = 0; i < bad.length; i++) bad[i].remove();
		var all = t.content.querySelectorAll("*");
		for (var j = 0; j < all.length; j++) {
			var el = all[j], attrs = Array.prototype.slice.call(el.attributes);
			for (var k = 0; k < attrs.length; k++) {
				var a = attrs[k], v = a.value.replace(/[\u0000-\u0020]+/g, "").toLowerCase();
				if (/^on/i.test(a.name) || a.name === "srcdoc" || /^(javascript|vbscript|data:text)/.test(v)) el.removeAttribute(a.name);
			}
			if (el.tagName === "A" && el.getAttribute("target") === "_blank") el.setAttribute("rel", "noopener");
		}
		return t.content;
	}

	/* Theme CSS can point at the theme's own files: url({{theme_url}}img/hero.jpg). */
	function fillCss(css, vars) {
		return String(css || "").replace(/\{\{\s*(theme_url|assets_url)\s*\}\}/g, function (m, k) { return (vars && vars[k]) || ""; });
	}
	/* A shadow root ignores @font-face, so the theme's font files are also declared on the page itself. */
	function hoistFonts(css) {
		var faces = String(css).match(/@font-face\s*\{[^}]*\}/g);
		if (!faces) return;
		var text = faces.join("\n");
		var have = document.head.querySelectorAll("style[data-p50-fonts]");
		for (var i = 0; i < have.length; i++) if (have[i].textContent === text) return;
		var st = document.createElement("style");
		st.setAttribute("data-p50-fonts", "");
		st.textContent = text;
		document.head.appendChild(st);
	}

	function addLink(href, into) {
		var l = document.createElement("link");
		l.rel = "stylesheet"; l.href = href;
		into.appendChild(l);
		return l;
	}

	/* ── The order form (built in; themes place it with {{order_form}}) ── */
	function buildForm(site, opts, onChosen) {
		var products = site.products || [];
		var chosen = "";
		var bundleFlagged = false; /* the "choose a bundle" message is showing */
		var phone = (site.contact && site.contact.phone) || "";
		/* No bundle is preselected: the buyer picks one, and the order can't go without it (see send). */
		var sel = h("select", { name: "product", required: true }, [h("option", { value: "", text: "Choose a bundle" })].concat(products.map(function (p) { return h("option", { value: p.code, text: p.name + " – " + naira(p.price) }); })));
		var stateSel = h("select", { name: "state", required: true }, [h("option", { value: "", text: "Select state" })].concat((site.states || []).map(function (s) { return h("option", { value: s, text: s }); })));
		var inputs = {
			full_name: h("input", { name: "full_name", type: "text", autocomplete: "name", required: true, maxlength: "120" }),
			phone: h("input", { name: "phone", type: "tel", autocomplete: "tel", inputmode: "tel", required: true, placeholder: "0803 123 4567" }),
			email: h("input", { name: "email", type: "email", autocomplete: "email", placeholder: "Optional" }),
			address: h("textarea", { name: "address", rows: "3", required: true, maxlength: "300", placeholder: "Street, town and landmark" }),
			website: h("input", { name: "website", type: "text", tabindex: "-1", autocomplete: "off" }),
		};
		var totalVal = h("strong", { text: "" });
		var err = h("div", { class: "p50-err", role: "alert", hidden: true });
		var submit = h("button", { type: "submit", class: "p50-btn", text: "Place order" });
		function updateTotal() {
			var p = products.filter(function (x) { return x.code === chosen; })[0];
			totalVal.textContent = p ? naira(p.price) : "";
		}
		function choose(code) {
			/* A code the store doesn't sell (a theme button for a bundle that isn't published) counts as no choice. */
			chosen = products.some(function (x) { return x.code === code; }) ? code : "";
			sel.value = chosen;
			if (chosen) { sel.removeAttribute("aria-invalid"); if (bundleFlagged) { bundleFlagged = false; err.hidden = true; } }
			updateTotal();
			onChosen(chosen);
		}
		function field(label, input) { return h("label", { class: "p50-field" }, [label, input]); }
		var form = h("form", { class: "p50-form", novalidate: true, onsubmit: function (e) { e.preventDefault(); send(); } }, [
			err,
			field("Full name", inputs.full_name),
			h("div", { class: "p50-row" }, [field("Phone number", inputs.phone), field("Email", inputs.email)]),
			field("Bundle", sel),
			field("State", stateSel),
			field("Delivery address", inputs.address),
			h("div", { class: "p50-hp", "aria-hidden": "true" }, [inputs.website]),
			h("div", { class: "p50-total" }, ["Total", totalVal]),
			submit,
		]);
		sel.addEventListener("change", function () { choose(sel.value); });
		var box = h("div", { class: "p50-order" }, [form]);

		function showError(msg) { bundleFlagged = false; err.textContent = msg; err.hidden = false; if (err.scrollIntoView) err.scrollIntoView({ block: "nearest" }); }

		function orderText() {
			var p = products.filter(function (x) { return x.code === chosen; })[0] || {};
			return "Hello, I want to order " + (p.name || "Prep50 books") + " (" + (p.price ? naira(p.price) : "") + ").\nName: " + inputs.full_name.value.trim() +
				"\nPhone: " + inputs.phone.value.trim() + "\nState: " + stateSel.value + "\nAddress: " + inputs.address.value.trim();
		}

		function send() {
			err.hidden = true;
			if (opts.preview) return showError("This is a preview, so orders aren't sent from here.");
			if (!chosen) {
				showError("Please choose a bundle.");
				bundleFlagged = true;
				sel.setAttribute("aria-invalid", "true");
				if (sel.focus) sel.focus();
				return;
			}
			if (!inputs.full_name.value.trim() || !inputs.phone.value.trim() || !stateSel.value || !inputs.address.value.trim()) return showError("Please fill in your name, phone number, state and address.");
			if (inputs.website.value) return; /* a bot filled the hidden field */
			submit.disabled = true; submit.textContent = "Sending…";
			post(site.order_url, {
				site: site.slug, product: chosen, full_name: inputs.full_name.value, phone: inputs.phone.value,
				email: inputs.email.value, state: stateSel.value, address: inputs.address.value,
			}, function (order) {
				if (!opts.preview) { saveOrder(order); goThanks(); lead(order); }  /* move first, so both events carry the /thank-you address */
				/* A theme with a thank-you page shows it in place of the store. */
				if (opts.onOrdered && opts.onOrdered(order)) return;
				box.innerHTML = "";
				var chat = waLink(site, "Hello, my order number is " + order.ref + ".");
				box.appendChild(h("div", { class: "p50-done", role: "status" }, [
					h("h3", { text: "Thank you, " + order.full_name.split(" ")[0] + "!" }),
					h("p", {}, ["Your order ", h("span", { class: "ref", text: order.ref }), " for ", h("strong", { text: order.product_name }), " (" + naira(order.amount) + ") has been received. " + (site.vars && site.vars.office_phone ? "We will call you from " + site.vars.office_phone : "We will call you") + " to confirm it and arrange delivery."]),
					h("div", { class: "p50-actions" }, chat ? [h("a", { class: "p50-btn wa", href: chat, target: "_blank", rel: "noopener", text: "Chat with us on WhatsApp" })] : []),
				]));
				if (box.scrollIntoView) box.scrollIntoView({ block: "center" });
			}, function (fault) {
				submit.disabled = false; submit.textContent = "Place order";
				if (!fault.network) return showError(fault.message);
				/* Can't reach the order system: take the order on WhatsApp instead. */
				var link = waLink(site, orderText());
				showError("We couldn't reach our order system just now." + (link ? " You can send your order to us on WhatsApp instead." : " Please call us on " + (phone || "the number on this page") + "."));
				if (link) err.appendChild(h("p", {}, [h("a", { class: "p50-btn wa", style: "margin-top:10px", href: link, target: "_blank", rel: "noopener", text: "Send my order on WhatsApp" })]));
			});
		}
		return { el: box, choose: choose };
	}

	/* A "read more" button: data-p50-toggle="<id>" opens and closes the element with that id (classes open / closed),
	 * which is what a script on the theme's own page would have done. */
	function toggleBox(btn, shadow) {
		var box = shadow.getElementById ? shadow.getElementById(btn.getAttribute("data-p50-toggle")) : null;
		if (!box) return;
		var open = box.classList.toggle("open");
		box.classList.toggle("closed", !open);
		if (!btn.__p50label) btn.__p50label = btn.textContent;
		btn.textContent = open ? "Show less \u2191" : btn.__p50label;
		btn.setAttribute("aria-expanded", String(open));
	}

	/* ── The thank-you page: the theme's second page, drawn in place of the store once an order is in ── */
	function thanks(root, site, opts, order) {
		var theme = site.theme || {};
		var shadow = root.shadowRoot || root.attachShadow({ mode: "open" });
		shadow.innerHTML = "";
		var style = document.createElement("style");
		var tcss = fillCss(theme.thanks_css, site.vars);
		hoistFonts(tcss);
		style.textContent = ":host{display:block}" + tcss;
		shadow.appendChild(style);
		var page = h("div", { class: "p50 p50-thanks p50-theme-" + (theme.key || "x") });
		shadow.appendChild(page);
		var vars = {};
		for (var k in (site.vars || {})) if (own(site.vars, k)) vars[k] = site.vars[k];
		vars.order_ref = order.ref || "";
		vars.order_first_name = String(order.full_name || "").split(" ")[0];
		vars.order_product = order.product_name || "";
		vars.order_amount_text = order.amount ? naira(order.amount) : "";
		vars.order_phone = order.phone || "";
		page.appendChild(scrub(render(parse(theme.thanks_html || ""), { vars: vars, products: site.products || [] }, null)));
		page.addEventListener("click", function (e) {
			var el = e.target && e.target.closest ? e.target.closest("[data-p50-back],[data-p50-toggle],a[href^='#']") : null;
			if (!el) return;
			e.preventDefault();
			if (el.hasAttribute("data-p50-toggle")) return toggleBox(el, shadow);
			if (el.hasAttribute("data-p50-back")) {
				if (!opts.preview && onThanksPage()) { try { history.pushState({}, "", "/"); } catch (x) { /* stay on this address */ } }
				var again = {};
				for (var o in opts) if (own(opts, o) && o !== "view") again[o] = opts[o];
				mount(root, site, again);
				if (root.scrollIntoView && !opts.preview) root.scrollIntoView({ block: "start" });
				return;
			}
			var id = (el.getAttribute("href") || "").slice(1);
			var target = id && shadow.getElementById ? shadow.getElementById(id) : null;
			if (target && target.scrollIntoView) target.scrollIntoView({ behavior: "smooth", block: "start" });
		});
		if (root.scrollIntoView && !opts.preview) root.scrollIntoView({ block: "start" });
	}

	function mount(root, site, opts) {
		opts = opts || {};
		var shadow = root.shadowRoot || root.attachShadow({ mode: "open" });
		shadow.innerHTML = "";
		var theme = site.theme || {};
		if (theme.font_url && /^https:\/\/fonts\.googleapis\.com\//.test(theme.font_url) && !document.querySelector('link[href="' + theme.font_url + '"]')) addLink(theme.font_url, document.head);
		/* The preview can ask for the thank-you page with a made-up order. */
		if (opts.view === "thanks" && theme.thanks_html) {
			var first = (site.products || [])[0] || {};
			return thanks(root, site, opts, { ref: "AF0000-DEMO", full_name: "Ada Obi", product_name: first.name || "Prep50 bundle", amount: first.price || 0, phone: (site.contact && site.contact.phone) || "08031234567" });
		}
		if (!opts.preview) watchHistory(root, site, opts);
		/* The /thank-you address: the thank-you page, with what is known of the order (it may be a plain visit). */
		if (!opts.preview && onThanksPage() && theme.thanks_html) {
			var seen = savedOrder() || {};
			thanks(root, site, opts, seen);
			pixel(site.pixel_id);
			lead(seen);
			return;
		}
		if (opts.css) addLink(opts.css, shadow);
		var host = document.createElement("style");
		var css = fillCss(theme.css, site.vars);
		hoistFonts(css);
		host.textContent = ":host{display:block}" + css;
		shadow.appendChild(host);

		var page = h("div", { class: "p50 p50-theme-" + (theme.key || "x") });
		var map = { primary: "--p50-primary", primaryText: "--p50-primary-text", accent: "--p50-accent", background: "--p50-bg", surface: "--p50-surface", text: "--p50-text", muted: "--p50-muted", radius: "--p50-radius" };
		var t = theme.tokens || {};
		for (var k in map) if (t[k]) page.style.setProperty(map[k], t[k]);
		shadow.appendChild(page);

		if (site.status !== "active") {
			page.appendChild(h("div", { class: "p50-closed", style: "padding:64px 20px;text-align:center" }, [h("h1", { text: "This store is closed" }), h("p", { text: "Please check back later." })]));
			return;
		}
		if (opts.cached) page.appendChild(h("p", { class: "p50-note", text: "Showing the last saved copy of this page. Prices may have changed; we confirm the final price when we call you." }));

		var ctx = { vars: site.vars || {}, products: site.products || [] };
		page.appendChild(scrub(render(parse(theme.html || ""), ctx, null)));

		var form = null;
		var slot = page.querySelector('[data-p50-slot="order-form"]');
		function mark(code) {
			var picks = page.querySelectorAll("[data-p50-choose]");
			for (var i = 0; i < picks.length; i++) {
				var on = picks[i].getAttribute("data-p50-choose") === code;
				picks[i].setAttribute("aria-pressed", on ? "true" : "false");
				picks[i].classList.toggle("is-chosen", on);
			}
		}
		var withThanks = {};
		for (var o2 in opts) if (own(opts, o2)) withThanks[o2] = opts[o2];
		withThanks.onOrdered = theme.thanks_html ? function (order) { thanks(root, site, opts, order); return true; } : null;
		form = buildForm(site, withThanks, mark);
		if (slot) slot.appendChild(form.el); else page.appendChild(form.el);

		/* Links inside the page: "choose a bundle" and in-page anchors, within the shadow root. */
		page.addEventListener("click", function (e) {
			var el = e.target && e.target.closest ? e.target.closest("[data-p50-choose],[data-p50-toggle],a[href^='#']") : null;
			if (!el) return;
			if (el.hasAttribute("data-p50-toggle")) { e.preventDefault(); return toggleBox(el, shadow); }
			var code = el.getAttribute("data-p50-choose");
			if (code) form.choose(code);
			var href = el.getAttribute("href");
			if (code || (href && href.charAt(0) === "#")) {
				e.preventDefault();
				var target = (href && href.length > 1 && shadow.getElementById ? shadow.getElementById(href.slice(1)) : null) || slot || form.el;
				if (target && target.scrollIntoView) target.scrollIntoView({ behavior: "smooth", block: "start" });
			}
		});

		pixel(site.pixel_id);
		if (!opts.preview) beacon(site);
	}

	/* Tell the office the page was loaded (a page view). Plain text, so it needs no preflight. */
	function beacon(site) {
		try {
			if (!site.hit_url) return;
			var body = JSON.stringify({ site: site.slug });
			if (navigator.sendBeacon) { navigator.sendBeacon(site.hit_url, new Blob([body], { type: "text/plain" })); return; }
			var x = new XMLHttpRequest();
			x.open("POST", site.hit_url, true);
			x.setRequestHeader("Content-Type", "text/plain");
			x.send(body);
		} catch (e) { /* counting a view must never break the page */ }
	}

	window.Prep50Store = { mount: mount };
})();
