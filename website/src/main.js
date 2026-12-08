// Header state on scroll, the active-section dot and the mobile menu. The page works without it.
const header = document.querySelector("[data-header]");
const button = document.querySelector("[data-menu-button]");
const menu = document.querySelector("[data-menu]");

// The links island fades in over the first 320 px. The dark fade behind logo and button only
// starts once the hero text leaves, so the glow at the top is never cut off.
const hero = document.querySelector(".hero");
const clamp = (v) => Math.min(1, Math.max(0, v));
let frame = 0;
const onScroll = () => {
  frame = 0;
  const y = window.scrollY;
  const fadeStart = hero ? hero.offsetHeight * 0.6 : 600;
  header.style.setProperty("--island", clamp((y - 40) / 280).toFixed(3));
  header.style.setProperty("--fade", clamp((y - fadeStart) / 240).toFixed(3));
};
onScroll();
window.addEventListener("scroll", () => (frame ||= requestAnimationFrame(onScroll)), { passive: true });

const links = new Map([...document.querySelectorAll("[data-spy]")].map((a) => [a.dataset.spy, a]));
const visible = new Set();
const spy = new IntersectionObserver(
  (entries) => {
    for (const e of entries) e.isIntersecting ? visible.add(e.target.id) : visible.delete(e.target.id);
    const current = [...links.keys()].find((id) => visible.has(id));
    for (const [id, a] of links) {
      if (id === current) a.setAttribute("aria-current", "true");
      else a.removeAttribute("aria-current");
    }
  },
  { rootMargin: "-45% 0px -50% 0px" },
);
for (const id of links.keys()) {
  const section = document.getElementById(id);
  if (section) spy.observe(section);
}

const setMenu = (open) => {
  menu.hidden = !open;
  header.classList.toggle("is-open", open);
  button.setAttribute("aria-expanded", String(open));
  button.setAttribute("aria-label", open ? button.dataset.labelClose : button.dataset.labelOpen);
};
button.addEventListener("click", () => setMenu(menu.hidden));
menu.addEventListener("click", (e) => {
  if (e.target.closest("a")) setMenu(false);
});
document.addEventListener("keydown", (e) => {
  if (e.key === "Escape" && !menu.hidden) {
    setMenu(false);
    button.focus();
  }
});
window.matchMedia("(min-width: 861px)").addEventListener("change", (e) => e.matches && setMenu(false));
