export function Horizon({ vault }: { vault: boolean }) {
  return <div class={`horizon${vault ? " vault" : ""}`} aria-hidden="true" />;
}
