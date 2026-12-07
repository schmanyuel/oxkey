// Header state on scroll, the active-section dot and the mobile menu. The page works without it.
const header = document.querySelector("[data-header]");
const button = document.querySelector("[data-menu-button]");
const menu = document.querySelector("[data-menu]");

const onScroll = () => header.classList.toggle("is-scrolled", window.scrollY > 8);
onScroll();
window.addEventListener("scroll", onScroll, { passive: true });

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
