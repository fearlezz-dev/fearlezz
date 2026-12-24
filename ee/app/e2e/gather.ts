// Runs once after every page look test: the films' animation times become one text (times.ts).
import { gathered } from "./times";

export default function gather(): void {
  gathered(process.env.FEARLEZZ_OUT ?? "e2e");
}
