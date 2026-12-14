import {
  Braces,
  BookOpen,
  Database,
  Component,
  Layers,
  MousePointerClick,
  Cloud,
  Notebook,
  Workflow,
  PenTool,
  Blocks,
  LayoutTemplate,
  type LucideIcon,
} from "lucide-react";

export type Entry = {
  name: string;
  description?: string;
  repo?: string;
  installs?: number;
  url?: string;
  title?: string;
  topic?: string;
  icon?: LucideIcon;
  path?: string;
};

// Public source references only. A repository is resolved to a commit on demand.
const anthropic = "anthropics/skills";
const vercel = "vercel-labs/agent-skills";
export const featured: Entry[] = [
  {
    name: "frontend-design",
    title: "Frontend design",
    topic: "Design",
    icon: LayoutTemplate,
    repo: anthropic,
    description:
      "Build distinctive interfaces with attention to typography, layout and motion.",
  },
  {
    name: "context7",
    title: "Context7",
    topic: "Documentation",
    icon: BookOpen,
    url: "https://mcp.context7.com/mcp",
    description:
      "Look up current library documentation and version-specific code examples.",
  },
  {
    name: "react-best-practices",
    title: "React best practices",
    topic: "Development",
    icon: Braces,
    repo: vercel,
    description:
      "Review React and Next.js code for rendering, data fetching and bundle performance.",
  },
  {
    name: "figma",
    title: "Figma",
    topic: "Design",
    icon: Component,
    url: "https://mcp.figma.com/mcp",
    description:
      "Bring design context, component details and screenshots from Figma into your workflow.",
  },
  {
    name: "webapp-testing",
    title: "Web app testing",
    topic: "Testing",
    icon: MousePointerClick,
    repo: anthropic,
    description:
      "Exercise local web apps with Playwright and inspect screenshots and browser logs.",
  },
  {
    name: "supabase-postgres-best-practices",
    title: "Postgres best practices",
    topic: "Development",
    icon: Database,
    repo: "supabase/agent-skills",
    description:
      "Check schema design, indexing choices and query performance in PostgreSQL.",
  },
  {
    name: "notion",
    title: "Notion",
    topic: "Productivity",
    icon: Notebook,
    url: "https://mcp.notion.com/mcp",
    description:
      "Search and update pages and databases in a connected Notion workspace.",
  },
  {
    name: "gh-fix-ci",
    title: "Fix GitHub CI",
    topic: "Testing",
    icon: Workflow,
    repo: "openai/skills",
    path: "skills/.curated/gh-fix-ci",
    description:
      "Investigate failed GitHub Actions checks and prepare a repair plan.",
  },
  {
    name: "mcp-builder",
    title: "MCP builder",
    topic: "Development",
    icon: Blocks,
    repo: anthropic,
    description:
      "Design and evaluate an MCP server that exposes tools for an external service.",
  },
  {
    name: "cloudflare-docs",
    title: "Cloudflare docs",
    topic: "Documentation",
    icon: Cloud,
    url: "https://docs.mcp.cloudflare.com/mcp",
    description:
      "Find Cloudflare product documentation and examples for Workers and other services.",
  },
  {
    name: "doc-coauthoring",
    title: "Document coauthoring",
    topic: "Productivity",
    icon: PenTool,
    repo: anthropic,
    description:
      "Turn notes and feedback into structured proposals, specs and decision documents.",
  },
  {
    name: "web-design-guidelines",
    title: "Web design guidelines",
    topic: "Design",
    icon: Layers,
    repo: vercel,
    description:
      "Review interfaces for accessibility, interaction patterns and visual consistency.",
  },
];

export function serverName(entry: Entry) {
  const parts = entry.name.split("/");
  const last = parts.at(-1)!;
  return (last === "mcp" && parts.length > 1 ? parts.at(-2)! : last).replace(
    /[^A-Za-z0-9_.-]/g,
    "-",
  );
}
export function publisher(entry: Entry) {
  if (entry.repo) return entry.repo;
  try {
    return new URL(entry.url!).hostname;
  } catch {
    return entry.name.split("/")[0];
  }
}
