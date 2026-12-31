# The General

Train a General at a Castle from Castle Age for 2,000 food and 2,000 gold.
He takes 60 seconds and one population slot. He fights as the same
[type](captain.md#four-types) as the realm's Captain. With civilisation
art installed he has his own figure and Castle portrait.

A new General takes up to ten available Captains within 24 tiles.
Their companies and Engineers stay with them. Those Captains leave local
defence and gathering duties as soon as they join. Once assigned, a Captain
can receive orders at any distance. Select the General to see the order,
the armies, their strengths, their Engineers and what they are doing.

## Giving orders

* **Move** or right-click the ground. Each Captain clears the route and
  destination with his own army. The General follows the rear Captain
  on a plain walk. Shift-click queues a later march.
* **Defeat** a known enemy. The General seeks a known Town Center or Castle,
  then other known buildings, then opponents in sight. Without a contact
  he searches the map. A peace agreement or defeat ends the campaign.
* **Trainer** sets how many Captains to keep. Check the price, choose a
  gathering point and click the map. The price covers missing Captains
  at 800 food and 800 gold each. It excludes later replacements and their
  soldiers. New Captains start with Train on and wait for troops before
  joining a march or campaign. Select one to change his mix
  or switch training off.

The target survives a new march or Stop. To release everyone, set zero
and choose a gathering point. Lowering the target releases excess Captains
and leaves excess paid orders in the Castle for the player. Raising it
again counts those purchases until delivery, including in the price preview.
Form also picks up nearby idle Captains before buying new ones. A General
uses idle Castles and respects the realm's management reserve.
Cancelling a Castle order refunds it. Lower the target to prevent a new
purchase when the General next checks for losses.

A player order to a Captain takes priority until it finishes. If you select
a General with his Captains and soldiers, one move goes to the General.
Stop on a delegated march holds that Captain until you give the General
a new order, even across queued legs.
Stop on your own detour cancels it and returns him to his General.
The General can move alone when every Captain is busy. With Captains on
the roster, a queued leg waits until at least one of them has taken and
finished the current leg. A refused destination is tried again after five
game seconds. A new destination can be tried immediately.
A soldier given a separate order still answers to you. Free Engineers can
help at one bridge or put up forward Barracks during a campaign.

## Losses

The companies of a fallen Captain finish their last orders and hold.
If the target calls for a replacement, a Castle must train him at full
price. He walks to the waiting companies before he can command them.
While a General shelters, the Captains keep marching. If a General dies, his Captains finish their orders independently. Nobody
in the field is promoted.

## Decisions

Each realm can supply a `GeneralMind` through `GameWorld::set_general_mind`.
Once per game second it sees the order, reports from its own Captains,
a known contact or search point and nearby production. It can dispatch
armies, move the General and request construction. The simulation checks
ownership, direct player orders and costs before carrying out the plan.
