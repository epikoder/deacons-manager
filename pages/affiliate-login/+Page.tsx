import { LoginForm } from "@/ui/LoginForm";
import { useTitle } from "@/ui/hooks";

const PASSWORD = "Demo1234!";

export default function Page() {
	useTitle("Affiliate sign in");
	return (
		<LoginForm
			portal="affiliate"
			title="Affiliate dashboard"
			lead="Your orders, earnings and store."
			emailLabel="Email"
			button="Sign in"
			aside="Selling Prep50 books and want a dashboard? Talk to the office."
			demo={[
				{ label: "Nanya Love Books", email: "nanya@demo.test", password: PASSWORD },
				{ label: "Winbest International", email: "winbest@demo.test", password: PASSWORD },
				{ label: "Mommacare Store", email: "momma@demo.test", password: PASSWORD },
			]}
		/>
	);
}
