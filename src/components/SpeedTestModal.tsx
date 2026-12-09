import { useEffect, useState } from "react"
import { ArrowDown, ArrowUp, ArrowUpDown, Gauge } from "lucide-react"
import { Button } from "../components/ui/button"
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog"
import { Field, FieldLabel } from "@/components/ui/field"
import { ToggleGroup, ToggleGroupItem } from "@/components/ui/toggle-group";
import { useFocusRestore } from "@/hooks/useFocusRestore";
import type { SpeedTestDirection } from "../types/lumina";

interface SpeedTestModalProps {
  open: boolean;
  totalAvailable: number;
  initialDirection: SpeedTestDirection;
  initialSizeMb: number;
  initialLimit: number;
  onClose: () => void;
  onStart: (
    direction: SpeedTestDirection,
    sizeMb: number,
    limit: number,
  ) => void;
}

const SIZES = [1, 5, 10, 50];
const LIMITS = [5, 10, 20, 50];

export function SpeedTestModal({
  open,
  totalAvailable,
  initialDirection,
  initialSizeMb,
  initialLimit,
  onClose,
  onStart,
}: SpeedTestModalProps) {
  const [direction, setDirection] =
    useState<SpeedTestDirection>(initialDirection);
  const [sizeMb, setSizeMb] = useState<number>(initialSizeMb);
  const [limit, setLimit] = useState<number>(initialLimit);
  const restoreFocus = useFocusRestore(open);

  useEffect(() => {
    if (!open) return;
    setDirection(initialDirection);
    setSizeMb(initialSizeMb);
    setLimit(initialLimit);
  }, [open, initialDirection, initialSizeMb, initialLimit]);

  // The dialog stays mounted while it is closed so that Radix can restore
  // the focus to the button that opened it.

  const effectiveLimit =
    limit <= 0 || limit >= totalAvailable ? 0 : limit;
  const testedCount = effectiveLimit > 0 ? effectiveLimit : totalAvailable;
  const multiplier = direction === "both" ? 2 : 1;
  const totalMb = testedCount * sizeMb * multiplier;
  const isHeavy = totalMb >= 500;

  return (
    <Dialog
      open={open}
      onOpenChange={(next) => {
        if (!next) {
          restoreFocus();
          onClose();
        }
      }}
    >
      <DialogContent className="sm:max-w-md">
        <DialogHeader>
          <DialogTitle className="flex items-center gap-2">
            <Gauge className="size-4 text-muted-foreground" strokeWidth={1.6} aria-hidden="true" />
            Speed test
          </DialogTitle>
          <DialogDescription>
            Measure how fast each server downloads and uploads.
          </DialogDescription>
        </DialogHeader>

        <div className="flex flex-col gap-5">
          <Field>
            <FieldLabel>What to measure</FieldLabel>
            <ToggleGroup
              type="single"
              variant="outline"
              value={direction}
              onValueChange={(v) => v && setDirection(v as SpeedTestDirection)}
              className="w-full [&>*]:flex-1"
            >
              <ToggleGroupItem value="download" className="h-8 text-[13px]">
                <ArrowDown data-icon="inline-start" />
                Download
              </ToggleGroupItem>
              <ToggleGroupItem value="upload" className="h-8 text-[13px]">
                <ArrowUp data-icon="inline-start" />
                Upload
              </ToggleGroupItem>
              <ToggleGroupItem value="both" className="h-8 text-[13px]">
                <ArrowUpDown data-icon="inline-start" />
                Both
              </ToggleGroupItem>
            </ToggleGroup>
          </Field>

          <Field>
            <div className="flex items-center justify-between gap-2">
              <FieldLabel>Data per server</FieldLabel>
              <span className="text-[11px] text-muted-foreground">
                More data gives steadier numbers
              </span>
            </div>
            <ToggleGroup
              type="single"
              variant="outline"
              value={String(sizeMb)}
              onValueChange={(v) => v && setSizeMb(Number(v))}
              className="w-full [&>*]:flex-1"
            >
              {SIZES.map((s) => (
                <ToggleGroupItem
                  key={s}
                  value={String(s)}
                  className="h-8 font-mono text-[13px] tabular-nums"
                >
                  {s} MB
                </ToggleGroupItem>
              ))}
            </ToggleGroup>
          </Field>

          {totalAvailable > 1 && (
            <Field>
              <div className="flex items-center justify-between gap-2">
                <FieldLabel>Servers to test</FieldLabel>
                <span className="font-mono text-[11px] tabular-nums text-muted-foreground">
                  {totalAvailable} available
                </span>
              </div>
              <ToggleGroup
                type="single"
                variant="outline"
                value={String(effectiveLimit)}
                onValueChange={(v) => v && setLimit(Number(v))}
                className="w-full flex-wrap [&>*]:flex-1"
              >
                {LIMITS.filter((n) => n < totalAvailable).map((n) => (
                  <ToggleGroupItem
                    key={n}
                    value={String(n)}
                    className="h-8 min-w-[44px] font-mono text-[13px] tabular-nums"
                  >
                    {n}
                  </ToggleGroupItem>
                ))}
                <ToggleGroupItem
                  value="0"
                  className="h-8 min-w-[64px] font-mono text-[13px] tabular-nums"
                >
                  All
                </ToggleGroupItem>
              </ToggleGroup>
            </Field>
          )}

          <div className="flex items-center justify-between gap-3 rounded-lg border border-hairline bg-field px-3.5 py-2.5">
            <span className="text-[13px] text-muted-foreground">
              Estimated data
            </span>
            <span
              className={`font-mono text-[12px] font-medium tabular-nums ${
                isHeavy ? "text-warning" : "text-foreground"
              }`}
            >
              {testedCount} × {sizeMb} MB
              {multiplier === 2 ? " × 2" : ""} = {totalMb} MB
            </span>
          </div>
        </div>

        <DialogFooter>
          <Button
            type="button"
            variant="ghost"
            onClick={() => {
              onClose();
              restoreFocus();
            }}
          >
            Cancel
          </Button>
          <Button
            type="button"
            onClick={() => {
              onStart(direction, sizeMb, effectiveLimit);
              onClose();
              restoreFocus();
            }}
          >
            Start the test
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
