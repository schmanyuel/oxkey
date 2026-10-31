import { useReveal } from "../hooks";
import { IconButton } from "./Buttons";

export function PasswordInput(p: {
  id: string; value: string; onInput: (v: string) => void; autoComplete?: string; resetKey?: unknown;
}) {
  const [shown, toggle] = useReveal(p.resetKey);
  return (
    <div class="with-action">
      <input
        id={p.id}
        class="input"
        type={(shown ? "text" : "password") as "text"}
        value={p.value}
        autoComplete={p.autoComplete ?? "off"}
        spellcheck={false}
        onInput={(e) => p.onInput(e.currentTarget.value)}
      />
      <IconButton
        icon={shown ? "eyeOff" : "eye"}
        label={shown ? "Hide password" : "Show password (hides after 10 seconds)"}
        pressed={shown}
        onClick={toggle}
      />
    </div>
  );
}
