import type { Metadata } from "next";
import { ListaDeVozes } from "@/components/lista-de-vozes";

export const metadata: Metadata = { title: "Vozes" };

export default function Pagina() {
  return <ListaDeVozes />;
}
