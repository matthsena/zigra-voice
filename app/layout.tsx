import type { Metadata } from "next";
import { Schibsted_Grotesk } from "next/font/google";
import { Menu } from "@/components/menu";
import { ProvedorDoTocador } from "@/components/tocador";
import "./globals.css";

const fonte = Schibsted_Grotesk({ variable: "--fonte", subsets: ["latin", "latin-ext"] });

export const metadata: Metadata = {
  title: { default: "Super Voz", template: "%s · Super Voz" },
  description: "Texto para fala, clonagem e mistura de vozes no seu computador, com a Kokoro.",
};

export default function RootLayout({ children }: LayoutProps<"/">) {
  return (
    <html lang="pt-BR" className={`${fonte.variable} antialiased`}>
      <body className="min-h-dvh font-sans md:pl-60">
        <ProvedorDoTocador>
          <Menu />
          <main className="mx-auto max-w-6xl px-4 pt-6 pb-40 md:px-8 md:pt-8 md:pb-28">{children}</main>
        </ProvedorDoTocador>
      </body>
    </html>
  );
}
