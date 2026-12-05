------------------------------- MODULE Escrow -------------------------------
(***************************************************************************)
(* The life of one job's escrow, as implemented in                         *)
(* crates/orb-settlement/src/engine.rs.                                    *)
(*                                                                         *)
(* The specification abstracts amounts to a single price P and time to a   *)
(* bounded natural-number clock. It states the two properties the engine   *)
(* is meant to have:                                                       *)
(*                                                                         *)
(*   Conservation  the price is always fully accounted for between the     *)
(*                 customer, the escrow and the worker;                    *)
(*   Termination   a funded job reaches a terminal state without any       *)
(*                 further action by either party, except while a dispute  *)
(*                 is waiting for its ruling.                              *)
(*                                                                         *)
(* STATUS: this module has been written to mirror the Rust engine and has  *)
(* NOT been run through TLC. Treat it as a precise statement of intent     *)
(* until a model-checking run is recorded here. A starting configuration   *)
(* is given in Escrow.cfg.                                                 *)
(***************************************************************************)
EXTENDS Naturals

CONSTANTS
    P,          \* the price, a positive natural
    Deadline,   \* latest time at which a delivery counts
    Window,     \* length of the review window, positive
    MaxTime     \* bound on the clock, for model checking

ASSUME /\ P \in Nat /\ P > 0
       /\ Deadline \in Nat
       /\ Window \in Nat /\ Window > 0
       /\ MaxTime \in Nat /\ MaxTime > Deadline + Window

VARIABLES
    state,        \* one of States
    now,          \* the clock
    deliveredAt,  \* time of delivery, or -1 represented as MaxTime + 1
    customer,     \* what the customer holds of the price
    escrow,       \* what the escrow holds
    worker        \* what the worker has been paid

vars == <<state, now, deliveredAt, customer, escrow, worker>>

States == {"posted", "funded", "delivered", "disputed",
           "settled", "refunded", "cancelled"}

Terminal == {"settled", "refunded", "cancelled"}

None == MaxTime + 1

TypeOK ==
    /\ state \in States
    /\ now \in 0..MaxTime
    /\ deliveredAt \in (0..MaxTime) \cup {None}
    /\ customer \in 0..P
    /\ escrow \in 0..P
    /\ worker \in 0..P

Init ==
    /\ state = "posted"
    /\ now = 0
    /\ deliveredAt = None
    /\ customer = P
    /\ escrow = 0
    /\ worker = 0

(***************************************************************************)
(* Actions taken by the parties.                                           *)
(***************************************************************************)

Cancel ==
    /\ state = "posted"
    /\ state' = "cancelled"
    /\ UNCHANGED <<now, deliveredAt, customer, escrow, worker>>

Fund ==
    /\ state = "posted"
    /\ now <= Deadline
    /\ state' = "funded"
    /\ customer' = customer - P
    /\ escrow' = escrow + P
    /\ UNCHANGED <<now, deliveredAt, worker>>

Deliver ==
    /\ state = "funded"
    /\ now <= Deadline
    /\ state' = "delivered"
    /\ deliveredAt' = now
    /\ UNCHANGED <<now, customer, escrow, worker>>

Accept ==
    /\ state = "delivered"
    /\ state' = "settled"
    /\ worker' = worker + escrow
    /\ escrow' = 0
    /\ UNCHANGED <<now, deliveredAt, customer>>

Dispute ==
    /\ state = "delivered"
    /\ now < deliveredAt + Window
    /\ state' = "disputed"
    /\ UNCHANGED <<now, deliveredAt, customer, escrow, worker>>

\* A ruling gives the worker any share s of the price, the rest goes back.
Rule ==
    /\ state = "disputed"
    /\ \E s \in 0..P :
        /\ worker' = worker + s
        /\ customer' = customer + (P - s)
    /\ escrow' = 0
    /\ state' = "settled"
    /\ UNCHANGED <<now, deliveredAt>>

(***************************************************************************)
(* Actions taken by the engine on its own (Engine::tick).                  *)
(***************************************************************************)

AutoAccept ==
    /\ state = "delivered"
    /\ now >= deliveredAt + Window
    /\ state' = "settled"
    /\ worker' = worker + escrow
    /\ escrow' = 0
    /\ UNCHANGED <<now, deliveredAt, customer>>

Refund ==
    /\ state = "funded"
    /\ now > Deadline
    /\ state' = "refunded"
    /\ customer' = customer + escrow
    /\ escrow' = 0
    /\ UNCHANGED <<now, deliveredAt, worker>>

Tick ==
    /\ now < MaxTime
    /\ now' = now + 1
    /\ UNCHANGED <<state, deliveredAt, customer, escrow, worker>>

Next ==
    \/ Cancel \/ Fund \/ Deliver \/ Accept \/ Dispute \/ Rule
    \/ AutoAccept \/ Refund \/ Tick

Spec ==
    /\ Init
    /\ [][Next]_vars
    /\ WF_vars(Tick)
    /\ WF_vars(AutoAccept)
    /\ WF_vars(Refund)

(***************************************************************************)
(* Properties.                                                             *)
(***************************************************************************)

Conservation == customer + escrow + worker = P

EscrowMatchesState ==
    /\ state \in {"funded", "delivered", "disputed"} => escrow = P
    /\ state \in {"posted"} \cup Terminal => escrow = 0

\* A late delivery is never recorded.
NoLateDelivery == deliveredAt # None => deliveredAt <= Deadline

\* A refund means the worker received nothing.
RefundIsWhole == state = "refunded" => (worker = 0 /\ customer = P)

\* Once funded, the job ends without further help, unless it is in dispute.
Termination ==
    (state = "funded") ~> (state \in Terminal \/ state = "disputed")

Safety == TypeOK /\ Conservation /\ EscrowMatchesState
                 /\ NoLateDelivery /\ RefundIsWhole
=============================================================================
