import { EventLogo } from "@/components/brand";
import { Button } from "@/components/ui/button";
import { loginUrl } from "@/lib/api";

/** What the API says in `?sign_in=` after a login that didn't work. */
const problems: Record<string, string> = {
  "not-allowed": "This account can't open the dashboard. Sign in with another one, or ask an organizer to add yours.",
  failed: "That sign-in didn't work. Try again.",
};

export function SignIn() {
  const problem = problems[new URLSearchParams(window.location.search).get("sign_in") ?? ""];

  return (
    <main className="grid min-h-svh place-items-center px-(--gutter) py-8">
      <div className="flex w-full max-w-sm flex-col animate-in fade-in duration-200">
        <EventLogo logo={undefined} className="mb-8 h-9 self-start" />
        <h1 className="text-3xl font-extrabold tracking-tight [font-stretch:125%]">Sign in</h1>
        <p className="mt-2 text-sm text-muted-foreground">This dashboard is for the people who organize the events.</p>
        {problem && (
          <p role="alert" className="mt-6 text-sm text-destructive">
            {problem}
          </p>
        )}
        <Button asChild className="mt-6">
          <a href={loginUrl()}>Sign in</a>
        </Button>
      </div>
    </main>
  );
}
