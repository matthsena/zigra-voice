import type { Metadata } from "next";
import { ApiLocal } from "@/components/api-local";

export const metadata: Metadata = { title: "API" };

export default function Pagina() {
  return <ApiLocal />;
}
