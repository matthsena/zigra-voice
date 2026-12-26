import type { Metadata } from "next";
import { Projetos } from "@/components/projetos";

export const metadata: Metadata = { title: "Estúdio" };

export default function Pagina() {
  return <Projetos />;
}
