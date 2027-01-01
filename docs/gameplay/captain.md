# The Captain

The Captain is an army leader, trained at a completed Castle in Castle Age.
Every type costs 800 food and 800 gold, takes 60 seconds and uses one
population slot. A Castle may train more than one. Ordinary cancellation rules
apply. The Steward is the economy specialist.

## Four types

Each civilisation has one type. It changes how the Captain himself fights.
His soldiers keep their own figures and civilisation bonuses.

| Type | Example | HP | Attack | Melee / pierce armour | Range | Seconds per hit | Tiles per second |
| --- | --- | ---: | --- | --- | ---: | ---: | ---: |
| Infantry | Goths | 390 | 23 melee | 6 / 5 | 1 | 2.00 | 1.06 |
| Cavalry | Franks | 350 | 22 melee | 5 / 6 | 1 | 1.80 | 1.40 |
| Archer | Britons | 355 | 22 pierce | 5 / 4 | 5 | 1.60 | 1.05 |
| Cavalry archer | Mongols | 385 | 22 pierce | 3 / 4 | 4 | 1.60 | 1.40 |

Spears counter both mounted types. Skirmishers counter both archers, and Elite
Skirmishers deal extra damage to cavalry archers. A realm without a
civilisation has the cavalry Captain. Whatever he fights as, he counts as an
officer in an army. A Captain won by conquest or surrender takes his new
realm's type and keeps the share of health he had. His Castle portrait and field figure are the same hero
when the civilisation pack is installed. His name stays the civilisation's title.
His card, the panel of a rival's Captain and the tooltip on the Castle button say
how he fights.

## Give one order

Select the Captain and right-click the ground, or choose **Pacify** and click
a destination. The companies fight enemies along the route and clear the area.
Clicking an enemy sends the army to its position. Shift or Ctrl queues another
destination. Stop cancels the march and its queue.

The destination comes first, then destroying enemies in sight, then keeping
the Captain alive, then preserving his men. The Captain follows behind the
formation. Neither losses nor wounds trigger an automatic withdrawal.
A computer player’s Vassal can call a nearby idle Captain to defend his Castle.

## Gather points and Castle guards

Set a training building’s gather point on the ground to have new soldiers
walk there and stand their ground. A new Captain leaves them there.
To give recruits to a Vassal, set the gather point directly on his occupied
Castle. Each recruit joins the first Vassal with fewer than 20 guards.
Once all are full, further recruits hold beside the Castle. A direct order takes a guard back. A Vassal leaves your other
soldiers and Captains alone. Recruits ordered for an army still join it.

Drag over a Captain and his men to give the same order as selecting him alone.
Other Captains in the selection each lead their own companies. An independent
soldier still takes the order. Select a soldier without his Captain to take
control of him until he finishes the order, including any queued legs. He keeps
his place and returns to command even if his company has marched far away.
A mixed Stop ends the Captain's march. Select the soldier separately to
cancel his own order. Formation and stance settings apply to the selected
group, leaving soldiers on separate orders alone.

## Companies and recruitment

A newly trained Captain takes idle soldiers within 24 tiles, in entity order.
He leaves other armies and individually ordered soldiers alone. He commands
his companies at any distance. Sheltered and embarked men keep their places.

### Losing the Captain

His companies finish their current orders and hold position. Only the player
can give them new orders. Other Captains, Rangers and Vassals leave them alone.
The Engineer stays with the companies. No soldier is promoted.

Train an individual Captain at a Castle for the full price. He walks to a
surviving company before he can give orders. If several armies need him, he
prefers one from that Castle, then the lowest fallen Captain ID. A Captain
ordered as part of a new army goes to that army instead. If the replacement
dies on the way, the companies keep waiting. Saving preserves the companies
and the journey.

### Training companies

The **Army** tab shows the company leaders, strengths and orders. Each
sergeant leads up to 20 infantry, 15 archers, 10 cavalry including scouts,
or 5 siege engines. The default Captain keeps each company together.
Splitting a company is a decision for the Captain, not a player command. Paid recruits keep their places in the ten companies.
A full infantry army can have 200 soldiers.

Use **Trainer** to set a mix of infantry, archers, heavy cavalry, siege and
scouts. Train buys recruits from production buildings within 50 tiles until
the army is full or you stop recruiting.

## Exchanging the mind

A Captain's decisions come from a `CaptainMind`, one for each realm, as a
computer player does. A match sets one with `GameWorld::set_captain_mind`;
without it the realm has `TodaysCaptain`, which plays as described here.

A mind is shown a `CaptainView`: the Captain, the companies he can order with
their soldiers, the destination of the march and the enemies and enemy
buildings his company sees now. It answers with a `CaptainPlan`: march the
army as one formation, order a company or the Captain apart with a move or
attack-move, or divide a company. When recruiting, it is shown a `RecruitView`
for each idle production building and names the units to try.

The player's orders stay the player's: the game asks no mind while a Captain
is held or under a direct attack order, and checks places, the training switch
and the mix itself. A mind keeps nothing between two calls, and the same view
must give the same answer at every worker count. The choice of mind belongs to
the running match. It is not saved.

An order to one company stands: repeating it sends on only the men who stopped
short. It ends when the army marches as one, or when the player stops, holds or
redirects the Captain. It is not saved either, so after loading the mind's next
turn gives it again, as today's march is given again: a loaded game asks the mind
again.

The player's march comes first. A detour never changes where he sent the army. A
mind has 60 of its turns in each march to do anything else than carry it out, as
one army to the leg or every company and the Captain to it; after them today's
march takes it to its end. A new march, Stop, hold or loading gives the turns
back.

The view has no terrain, no allies, no own buildings and no memory of earlier
sightings yet.

## Engineers and rivers

An Engineer (Siege Workshop, Castle Age, 60 food and 40 gold, 25 seconds) is a
builder who walks behind the archers. He builds and repairs as fast as three
villagers and never gathers, farms or fights. Each Captain has room for **one
Engineer** in addition to his ten fighting companies and up to 200 soldiers.

A Captain takes an idle Engineer within 24 tiles when he forms his army or
starts a march. You can also select a free Engineer with the Captain to fill
that place. An Engineer on a direct order still has his place.

With **Train** enabled, a nearby Siege Workshop fills the vacancy, including
after a loss. The Engineer is paid for and queued like a soldier, separately
from the five combat sliders. A queued Engineer reserves the place until
he joins or the order is cancelled.

At the bank the Captain compares walks to the goal, including later crossings.
He chooses the shortest walk, breaking ties in favour of less new deck. If
the route exceeds 4,096 steps or 65,536 weighted probes, or reaches unexplored water,
he looks for a known crossing within 24 tiles of the frontier. His Engineer lays
the first bridge for the ordinary 25 wood and 5 stone per tile. The ranks wait,
cross together and repeat the survey at the next river. If an optional bridge
cannot be built, they take the existing land route.
On connected land a new bridge must save more than five tiles of walking
plus one per paid deck tile, and the army must be able to afford it.
The panel and `CaptainStatus.crossing` report progress.

| State | Meaning |
| --- | --- |
| Laying | The Engineer is working on the bridge |
| NoEngineer | The Captain waits for a direct order or recruitment to finish, otherwise the march ends at the bank |
| NoPlace | No known site near the bank; the march ends there |
| NoMaterials | He waits and looks again every three seconds |
| Enemies | Visible armed enemies, soldiers or towers, within eight tiles of either end; he waits too |

A new order or Stop ends the wait. An Engineer carrying out a direct order finishes it first. `economy/captain/crossing.rs` holds the rule,
and the counter `army_bridges` counts the bridges laid this way. An AI realm
whose army finds water in its way trains Engineers until it has two and sends
those it has to the bridge; without one it sends a villager, as before.
