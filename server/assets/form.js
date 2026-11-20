/* Prep50 order form connector.
 *
 * For a page with its own design: keep the page and the form, and let this script send the order.
 *
 *   <form data-p50-form data-site="prep50" data-success="/thank-you">
 *     <input name="full_name"> <input name="phone"> <input name="email">
 *     <select name="state">…</select> <textarea name="address"></textarea>
 *     <input type="checkbox" name="bundle" value="jamb-science"> …
 *     <p data-p50-error></p>
 *     <button type="submit">Place my order</button>
 *   </form>
 *   <script src="https://<bucket>/…/affiliates/v1/form.js" async></script>
 *
 * Fields are found by name: full_name (or fullname, name), phone, email, state, address, and `bundle` (any
 * number of checkboxes, or one select/radio), each worth `code` or `code-stream`, e.g. `jamb-science`.
 * The bundles and their prices belong to the database, not the page: put `<div data-p50-bundles></div>` in the
 * form and the bundles are drawn from the store's published products (with today's prices), `<select name="state"
 * data-p50-states>` is filled with the states, and `[data-p50-total]` shows the total of what is ticked.
 * All the bundles ticked make one order with one number (add data-separate="true" for one order per bundle).
 * The server checks everything and works out the prices itself.
 *
 * What happens next:
 *   - the form gets a `p50:order` event whose detail is the server's answer ({ ref, refs, orders, amount, … });
 *     a `p50:error` event is sent when the order was refused;
 *   - `data-success="/thank-you"` moves the browser there (with ?ref=…), or `data-done="#thanks"` shows that
 *     element and hides the form; text in [data-p50-ref], [data-p50-amount] and [data-p50-name] is filled in;
 *   - a message for the customer goes in [data-p50-error] (made after the button if the form has none).
 *
 * A page built with a framework can call `Prep50Form.order({ site, full_name, phone, … bundles: [...] })`
 * instead; it returns a promise of the same answer. `Prep50Form.site("prep50")` returns the store's published
 * prices and states.
 */
(function () {
	"use strict";
	if (window.Prep50Form) return;

	var script = document.currentScript;
	if (!script) {
		var all = document.getElementsByTagName("script");
		for (var i = all.length - 1; i >= 0; i--) {
			if (/affiliates\/v1\/form\.js/.test(all[i].src)) { script = all[i]; break; }
		}
	}
	var root = script && script.src ? script.src.replace(/[^\/]*$/, "").replace(/v1\/$/, "") : "";
	var sites = {};

	function request(method, url, body) {
		return new Promise(function (resolve, reject) {
			var x = new XMLHttpRequest();
			x.open(method, url, true);
			x.timeout = 20000;
			if (body) x.setRequestHeader("Content-Type", "application/json");
			x.onload = function () {
				var j = null;
				try { j = JSON.parse(x.responseText); } catch (e) { /* not JSON */ }
				if (x.status >= 200 && x.status < 300) return resolve(j);
				var msg = j && j.error && j.error.message;
				reject(new Error(typeof msg === "string" && msg ? msg : "We couldn't send your order. Please try again, or call us to order."));
			};
			x.onerror = x.ontimeout = function () { reject(new Error("We couldn't reach the order service. Please check your connection and try again.")); };
			x.send(body ? JSON.stringify(body) : null);
		});
	}

	/** The store's published data (prices, states, the address orders go to). */
	function site(slug) {
		slug = String(slug || "").toLowerCase();
		if (!slug) return Promise.reject(new Error("no store was named"));
		if (!sites[slug]) {
			sites[slug] = request("GET", root + "sites/" + encodeURIComponent(slug) + ".json").then(function (j) { return j && j.data ? j.data : j; });
			sites[slug].then(null, function () { delete sites[slug]; });
		}
		return sites[slug];
	}

	function order(payload, opts) {
		opts = opts || {};
		var slug = String(payload.site || opts.site || "").toLowerCase();
		var go = function (api) { return request("POST", api, Object.assign({}, payload, { site: slug })); };
		if (opts.api) return go(opts.api).then(unwrap);
		return site(slug).then(function (s) { return go(s.order_url); }).then(unwrap);
	}
	function unwrap(j) { return j && j.data ? j.data : j; }

	function field(form, names) {
		for (var i = 0; i < names.length; i++) {
			var el = form.elements[names[i]];
			if (!el) continue;
			if (el.tagName) return el;          // one control (a select too, which also has a length)
			if (el.length) return el[0];        // several controls with the same name
		}
		return null;
	}
	function val(form, names) { var el = field(form, names); return el ? String(el.value || "").trim() : ""; }

	function bundles(form) {
		var out = [];
		var els = form.querySelectorAll("[name=bundle], [name='bundle[]']");
		for (var i = 0; i < els.length; i++) {
			var el = els[i];
			if (el.tagName === "SELECT") {
				for (var k = 0; k < el.selectedOptions.length; k++) if (el.selectedOptions[k].value) out.push(el.selectedOptions[k].value);
			} else if ((el.type === "checkbox" || el.type === "radio") ? el.checked : el.value) {
				out.push(el.value);
			}
		}
		return out;
	}

	function messageBox(form) {
		var m = form.querySelector("[data-p50-error]");
		if (!m) {
			m = document.createElement("p");
			m.setAttribute("data-p50-error", "");
			m.style.cssText = "color:#b3261e;font:14px/1.4 system-ui,sans-serif;margin:12px 0 0";
			var btn = form.querySelector("[type=submit]");
			if (btn && btn.parentNode) btn.parentNode.insertBefore(m, btn.nextSibling); else form.appendChild(m);
		}
		m.setAttribute("role", "alert");
		return m;
	}

	function fill(scope, sel, text) {
		var els = scope.querySelectorAll(sel);
		for (var i = 0; i < els.length; i++) els[i].textContent = text;
	}
	function naira(n) { return "₦" + Number(n || 0).toLocaleString("en-NG"); }

	var STREAMS = { science: "Science", art: "Art", commercial: "Commercial" };

	function el(tag, cls, text) {
		var e = document.createElement(tag);
		if (cls) e.className = cls;
		if (text) e.textContent = text;
		return e;
	}

	/** Draws the bundles, the states and the running total from what the store has published. */
	function hydrate(form, slug) {
		var box = form.querySelector("[data-p50-bundles]");
		var states = form.querySelector("select[data-p50-states]");
		var total = form.querySelectorAll("[data-p50-total]");
		function sum() {
			var n = 0, picked = form.querySelectorAll("[name=bundle]:checked");
			for (var i = 0; i < picked.length; i++) n += Number(picked[i].getAttribute("data-price")) || 0;
			for (var k = 0; k < total.length; k++) total[k].textContent = naira(n);
		}
		form.addEventListener("change", sum);
		if (!box && !states) return sum();
		site(slug).then(function (s) {
			if (states && states.options.length <= 1) {
				(s.states || []).forEach(function (name) { var o = document.createElement("option"); o.value = name; o.textContent = name; states.appendChild(o); });
			}
			if (box) {
				var want = (box.getAttribute("data-streams") || "science,art,commercial").split(",");
				box.innerHTML = "";
				(s.products || []).forEach(function (p) {
					var group = el("div", "p50-bundle-group");
					var title = el("p", "p50-bundle-title", p.name + " ");
					title.appendChild(el("span", "p50-bundle-price", naira(p.price)));
					group.appendChild(title);
					want.forEach(function (st) {
						st = st.trim();
						if (!STREAMS[st]) return;
						var label = el("label", "p50-bundle");
						var input = document.createElement("input");
						input.type = "checkbox"; input.name = "bundle"; input.value = p.code + "-" + st;
						input.setAttribute("data-price", String(p.price));
						label.appendChild(input);
						label.appendChild(document.createTextNode(" " + STREAMS[st] + (p.books ? " \u00B7 " + p.books + " books" : "")));
						group.appendChild(label);
					});
					box.appendChild(group);
				});
			}
			sum();
		}, function () {
			if (box) box.textContent = "The bundles couldn\u2019t be loaded. Please refresh the page, or call us to order.";
		});
	}

	function attach(form) {
		if (form.__p50) return;
		form.__p50 = true;
		form.setAttribute("novalidate", "");
		hydrate(form, form.getAttribute("data-site") || (script && script.getAttribute("data-site")) || "");
		if (!form.querySelector("[name=website]")) {
			var trap = document.createElement("input");
			trap.type = "text"; trap.name = "website"; trap.tabIndex = -1; trap.autocomplete = "off";
			trap.setAttribute("aria-hidden", "true");
			trap.style.cssText = "position:absolute;left:-9999px;width:1px;height:1px;opacity:0";
			form.appendChild(trap);
		}
		var sending = false;
		form.addEventListener("submit", function (e) {
			e.preventDefault();
			if (sending) return;
			var msg = messageBox(form);
			msg.textContent = "";
			var btn = form.querySelector("[type=submit]");
			var label = btn ? btn.textContent : "";
			var picked = bundles(form);
			if (!picked.length) { msg.textContent = "Please choose at least one bundle."; return; }
			var payload = {
				site: form.getAttribute("data-site") || (script && script.getAttribute("data-site")) || "",
				full_name: val(form, ["full_name", "fullname", "name"]),
				phone: val(form, ["phone", "tel"]),
				email: val(form, ["email"]),
				state: val(form, ["state"]),
				address: val(form, ["address"]),
				website: val(form, ["website"]),
				bundles: picked
			};
			if (form.getAttribute("data-separate") === "true") payload.separate = true;
			sending = true;
			if (btn) { btn.disabled = true; btn.textContent = form.getAttribute("data-sending") || "Sending…"; }
			order(payload, { api: form.getAttribute("data-api") || (script && script.getAttribute("data-api")) || "" }).then(function (res) {
				var ev = new CustomEvent("p50:order", { bubbles: true, detail: res });
				form.dispatchEvent(ev);
				try { sessionStorage.setItem("p50.order", JSON.stringify(res)); } catch (x) { /* private mode */ }
				var done = form.getAttribute("data-done");
				var to = form.getAttribute("data-success");
				if (to) {
					location.assign(to + (to.indexOf("?") < 0 ? "?" : "&") + "ref=" + encodeURIComponent(res.ref));
				} else if (done && document.querySelector(done)) {
					var d = document.querySelector(done);
					fill(d, "[data-p50-ref]", (res.refs || [res.ref]).join(", "));
					fill(d, "[data-p50-amount]", naira(res.amount));
					fill(d, "[data-p50-name]", String(res.full_name || "").split(" ")[0]);
					d.hidden = false;
					d.style.display = "";
					form.hidden = true;
					form.style.display = "none";
				}
			}, function (err) {
				msg.textContent = err.message;
				form.dispatchEvent(new CustomEvent("p50:error", { bubbles: true, detail: { message: err.message } }));
			}).then(function () {
				sending = false;
				if (btn) { btn.disabled = false; btn.textContent = label; }
			});
		});
	}

	function scan() {
		var forms = document.querySelectorAll("form[data-p50-form]");
		for (var i = 0; i < forms.length; i++) attach(forms[i]);
	}

	window.Prep50Form = { attach: attach, order: order, site: site };
	if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", scan); else scan();
})();
