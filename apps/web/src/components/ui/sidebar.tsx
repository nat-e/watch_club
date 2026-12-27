import { cva, type VariantProps } from "class-variance-authority"
import { cn } from "cn"
import { PanelLeftIcon } from "lucide-react"
import * as React from "react"
import { useTranslation } from "react-i18next"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import {
  Sheet,
  SheetContent,
  SheetDescription,
  SheetHeader,
  SheetTitle,
} from "@/components/ui/sheet"
import {
  Tooltip,
  TooltipContent,
  TooltipProvider,
  TooltipTrigger,
} from "@/components/ui/tooltip"
import { useMediaQuery } from "@/lib/media-query"

// The narrowest windows with the strip and with the full sidebar: Tailwind's `md` and `lg`
const STRIP_WINDOW = "(width >= 48rem)"
const FULL_WINDOW = "(width >= 64rem)"

/**
 * The way the sidebar shows, which the window's width alone decides:
 * - `sheet`: hidden, until the page's `SidebarTrigger` slides it in over the page
 * - `strip`: beside the page, as a strip of icons with their names as tooltips
 * - `full`: beside the page, with the names
 */
type SidebarMode = "sheet" | "strip" | "full"

interface SidebarContextValue {
  mode: SidebarMode
  /** Whether the sidebar shows over the page, as a `sheet` */
  isSheetOpen: boolean
  setIsSheetOpen: (isOpen: boolean) => void
}

const SidebarContext = React.createContext<SidebarContextValue | null>(null)

/** Returns how the sidebar shows, for the components in a `SidebarProvider`. */
function useSidebar() {
  const context = React.useContext(SidebarContext)
  if (!context) {
    throw new Error("useSidebar must be used within a SidebarProvider.")
  }

  return context
}

/** Returns how the sidebar shows, and follows the window's width before the browser paints. */
function useSidebarMode(): SidebarMode {
  const hasRoomForStrip = useMediaQuery(STRIP_WINDOW)
  const hasRoomForFull = useMediaQuery(FULL_WINDOW)
  if (hasRoomForFull) {
    return "full"
  }
  return hasRoomForStrip ? "strip" : "sheet"
}

/** The frame of the whole window: a `Sidebar`, and the page beside it in a `SidebarInset`. */
function SidebarProvider({ children }: { children: React.ReactNode }) {
  const mode = useSidebarMode()
  const [isSheetOpen, setIsSheetOpen] = React.useState(false)
  // Else the sheet would open by itself once the window is narrow again
  if (mode !== "sheet" && isSheetOpen) {
    setIsSheetOpen(false)
  }

  const contextValue: SidebarContextValue = React.useMemo(
    () => ({ mode, isSheetOpen, setIsSheetOpen }),
    [mode, isSheetOpen]
  )

  return (
    <SidebarContext.Provider value={contextValue}>
      <div data-slot="sidebar-wrapper" className="flex min-h-svh w-full">
        {children}
      </div>
    </SidebarContext.Provider>
  )
}

/** The sidebar itself. It has no border: its color sets it apart from the page. */
function Sidebar({ children }: { children: React.ReactNode }) {
  const { mode, isSheetOpen, setIsSheetOpen } = useSidebar()
  const { t } = useTranslation("web")

  if (mode === "sheet") {
    return (
      <Sheet open={isSheetOpen} onOpenChange={setIsSheetOpen}>
        <SheetContent
          data-slot="sidebar"
          side="left"
          showCloseButton={false}
          className="gap-0 bg-sidebar text-sidebar-foreground"
        >
          <SheetHeader className="sr-only">
            <SheetTitle>{t(($) => $.web.sidebar.title)}</SheetTitle>
            <SheetDescription>
              {t(($) => $.web.sidebar.description)}
            </SheetDescription>
          </SheetHeader>
          {children}
        </SheetContent>
      </Sheet>
    )
  }

  return (
    // Keeps the sidebar's room beside the page, as it stays in place while the page scrolls
    <div
      data-slot="sidebar"
      data-mode={mode}
      className="group/sidebar w-64 shrink-0 data-[mode=strip]:w-12"
    >
      <div
        data-slot="sidebar-container"
        className="fixed inset-y-0 z-10 flex w-[inherit] flex-col bg-sidebar text-sidebar-foreground"
      >
        {/* No delay, as the strip's icons alone may not say enough */}
        <TooltipProvider delay={0}>{children}</TooltipProvider>
      </div>
    </div>
  )
}

/** The button that slides the sidebar in, which only shows while the sidebar is a `sheet`. */
function SidebarTrigger() {
  const { mode, setIsSheetOpen } = useSidebar()
  const { t } = useTranslation("web")

  if (mode !== "sheet") {
    return null
  }

  return (
    <Button
      data-slot="sidebar-trigger"
      variant="ghost"
      size="icon-sm"
      onClick={() => {
        setIsSheetOpen(true)
      }}
    >
      <PanelLeftIcon />
      <span className="sr-only">{t(($) => $.web.sidebar.toggle)}</span>
    </Button>
  )
}

/** The page beside the sidebar. */
function SidebarInset({ children }: { children: React.ReactNode }) {
  return (
    <main
      data-slot="sidebar-inset"
      className="relative flex w-full flex-1 flex-col bg-background"
    >
      {children}
    </main>
  )
}

/** The middle of the sidebar, which scrolls in a window too short for all of it. */
function SidebarContent({ children }: { children: React.ReactNode }) {
  return (
    <div
      data-slot="sidebar-content"
      className="no-scrollbar min-h-0 flex-1 overflow-y-auto"
    >
      {children}
    </div>
  )
}

/** The bottom of the sidebar, always in view. */
function SidebarFooter({ children }: { children: React.ReactNode }) {
  return (
    <div data-slot="sidebar-footer" className="border-t border-sidebar-border">
      {children}
    </div>
  )
}

/** A list of `SidebarMenuButton`s, each in its `<li>`. */
function SidebarMenu({ children }: { children: React.ReactNode }) {
  return (
    <ul
      data-slot="sidebar-menu"
      className="flex flex-col gap-px p-2 group-data-[mode=strip]/sidebar:items-center group-data-[mode=strip]/sidebar:px-0"
    >
      {children}
    </ul>
  )
}

const sidebarMenuButtonVariants = cva(
  "relative flex w-full items-center gap-2 rounded-md px-2 text-left text-sm ring-sidebar-ring outline-hidden group-data-[mode=strip]/sidebar:w-control-sm group-data-[mode=strip]/sidebar:justify-center group-data-[mode=strip]/sidebar:px-0 group-data-[mode=strip]/sidebar:pointer-coarse:w-touch-target hover:bg-sidebar-accent focus-visible:ring-2 active:bg-sidebar-accent data-active:bg-selected data-active:hover:bg-selected [&_svg]:size-4 [&_svg]:shrink-0",
  {
    variants: {
      size: {
        // Taller for fingers
        default: "h-9 pointer-coarse:h-touch-target",
        lg: "h-12",
      },
    },
    defaultVariants: {
      size: "default",
    },
  }
)

/**
 * A button or, with `render`, a link of the sidebar: an icon, or what stands for one, and its name in
 * a `SidebarMenuLabel`. `isActive` highlights the one of the current page.
 */
function SidebarMenuButton({
  isActive = false,
  size,
  tooltip,
  className,
  ...props
}: React.ComponentProps<typeof TooltipTrigger> &
  VariantProps<typeof sidebarMenuButtonVariants> & {
    isActive?: boolean
    /** Its name, which the strip only has room for in a tooltip */
    tooltip: string
  }) {
  const { mode } = useSidebar()

  return (
    <Tooltip disabled={mode !== "strip"}>
      <TooltipTrigger
        data-slot="sidebar-menu-button"
        data-active={isActive || undefined}
        className={cn(sidebarMenuButtonVariants({ size, className }))}
        {...props}
      />
      <TooltipContent side="right">{tooltip}</TooltipContent>
    </Tooltip>
  )
}

/** The name of a `SidebarMenuButton`, which only screen readers get in the strip. */
function SidebarMenuLabel({
  className,
  ...props
}: React.ComponentProps<"span">) {
  return (
    <span
      data-slot="sidebar-menu-label"
      className={cn(
        "min-w-0 flex-1 truncate group-data-[mode=strip]/sidebar:sr-only",
        className
      )}
      {...props}
    />
  )
}

/**
 * The number of new things behind a `SidebarMenuButton`, at its end, or over its icon's corner in the
 * strip.
 */
function SidebarMenuBadge(props: {
  "aria-hidden": "true"
  children: React.ReactNode
}) {
  return (
    <Badge
      data-slot="sidebar-menu-badge"
      variant="highlight"
      size="sm"
      // In the strip, the button centers its icon, so the badge's place is from the button's center.
      // A longer number grows over the icon, as the strip ends just after the badge
      className="group-data-[mode=strip]/sidebar:absolute group-data-[mode=strip]/sidebar:top-[calc(50%-1.125rem)] group-data-[mode=strip]/sidebar:right-[calc(50%-1.25rem)] group-data-[mode=strip]/sidebar:px-tight group-data-[mode=strip]/sidebar:py-0"
      {...props}
    />
  )
}

export {
  Sidebar,
  SidebarContent,
  SidebarFooter,
  SidebarInset,
  SidebarMenu,
  SidebarMenuBadge,
  SidebarMenuButton,
  SidebarMenuLabel,
  SidebarProvider,
  SidebarTrigger,
  useSidebar,
}
