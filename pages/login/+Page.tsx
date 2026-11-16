import { LoginForm } from "@/ui/LoginForm";
import { useTitle } from "@/ui/hooks";

const PASSWORD = "Demo1234!";

export default function Page() {
	useTitle("Staff sign in");
	return (
		<LoginForm
			portal="office"
			title="Deacons back office"
			lead="Staff sign in"
			emailLabel="Work email"
			button="Sign in"
			demo={[
				{ label: "Owner", email: "owner@demo.test", password: PASSWORD },
				{ label: "Manager", email: "manager@demo.test", password: PASSWORD },
				{ label: "Dispatcher", email: "dispatcher@demo.test", password: PASSWORD },
				{ label: "Stock keeper", email: "stock@demo.test", password: PASSWORD },
				{ label: "Accountant", email: "accountant@demo.test", password: PASSWORD },
				{ label: "Viewer", email: "viewer@demo.test", password: PASSWORD },
			]}
		/>
	);
}
