import type { Metadata } from "next";
import { ClonarVoz } from "@/components/clonar-voz";

export const metadata: Metadata = { title: "Clonar voz" };

export default function Pagina() {
  return <ClonarVoz />;
}
