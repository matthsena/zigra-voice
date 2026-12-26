import type { Metadata } from "next";
import { MisturarVozes } from "@/components/misturar-vozes";

export const metadata: Metadata = { title: "Misturar vozes" };

export default function Pagina() {
  return <MisturarVozes />;
}
