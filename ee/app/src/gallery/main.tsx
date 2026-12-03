// The style gallery (style.html): every part of the drawing style on one page, for the
// `ee-page-look` stills. Only the dev server serves it; the host never ships it.

import { render } from "solid-js/web";
import { Gallery } from "./Gallery";
import "../page.css";

const root = document.getElementById("app");
if (root) render(() => <Gallery />, root);
