import { ChargeStatus } from "@evd/sdk";

export function chargeStatus(status: ChargeStatus): string {
  switch (status) {
    case ChargeStatus.PENDING:
      return "pending";
    case ChargeStatus.APPROVED:
      return "paid";
    case ChargeStatus.DECLINED:
      return "declined";
    case ChargeStatus.BALANCE_TOO_LOW:
      return "balance too low";
    case ChargeStatus.TIMED_OUT:
      return "timed out";
  }
}
