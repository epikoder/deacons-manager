/** One placeholder page, served for every `/storefronts/<id>` by the host's rewrite (see the README). The page reads its id
 * from the address (`useRouteId`). */
export function onBeforePrerenderStart() {
	return ["/storefronts/_"];
}
