import type { Metadata } from "next";
import { Suspense } from "react";
import { Estudio } from "@/components/estudio";

export const metadata: Metadata = { title: "Estúdio" };

export default function Pagina({ params }: PageProps<"/estudio/[id]">) {
  return (
    <Suspense fallback={<p className="text-suave">Abrindo o projeto</p>}>
      {params.then(({ id }) => (
        <Estudio key={id} id={id} />
      ))}
    </Suspense>
  );
}
