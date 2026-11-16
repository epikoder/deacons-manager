import { LoginForm } from "@/ui/LoginForm";
import { useTitle } from "@/ui/hooks";

const PASSWORD = "Demo1234!";

export default function Page() {
	useTitle("Agent sign in");
	return (
		<LoginForm
			portal="agent"
			title="Agent portal"
			lead="Mark your deliveries and count your stock."
			emailLabel="Your email"
			button="Sign in to deliver"
			aside="No login yet? Ask the office to create one for you."
			demo={[
				{ label: "Chidi Okafor · Anambra", email: "chidi@demo.test", password: PASSWORD },
				{ label: "Aisha Bello · Kano", email: "aisha@demo.test", password: PASSWORD },
				{ label: "Tunde Adeyemi · Lagos", email: "tunde@demo.test", password: PASSWORD },
			]}
		/>
	);
}
