BEGIN;
--
-- Add field channel to order
--
ALTER TABLE "shop_order" ADD COLUMN "channel" varchar(20) DEFAULT 'web' NOT NULL;
ALTER TABLE "shop_order" ALTER COLUMN "channel" DROP DEFAULT;
--
-- Raw Python operation
--
-- THIS OPERATION CANNOT BE WRITTEN AS SQL
COMMIT;
