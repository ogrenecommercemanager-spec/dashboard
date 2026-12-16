import subprocess
from concurrent.futures import ThreadPoolExecutor
from uuid import UUID, uuid4
from check_live import check, staff_account

# Isolated migrated database and matching local API only.
def sql(statement, blocked=False):
    result = subprocess.run(["docker","exec","-i","oem031-live","psql","-XAtq",
                             "-U","postgres","-d","guard036","-v","ON_ERROR_STOP=1"],
                            input=statement,text=True,capture_output=True,timeout=15)
    if blocked:
        assert result.returncode and 'active_primary_owner' in result.stderr, result.stderr
    else:
        assert not result.returncode, result.stderr
    return result.stdout.strip()


def run():
    _, _, founder = staff_account()
    email, _, next_owner = staff_account()
    def create(token):
        return UUID(check(18036,"POST","/v1/businesses",201,dict(name="Transfer"),
                          firebase=token,business=None,key=str(uuid4()))[0]["id"])
    store = create(founder)
    other = create(founder)
    initial = dict(firebase=founder,business=str(store))
    successor = dict(firebase=next_owner,business=str(store))
    def post(path, data, key=None):
        return check(18036,"POST","/v1/"+path,201,data,key=key,**initial)[0]
    item = post("products",dict(name="Wax",slug="wax",unit_price_minor=350))
    order = post("orders",dict(items=[dict(product_id=item["id"],quantity=1)]),str(uuid4()))
    code = post("invitations",dict(role="admin",email=email))
    check(18036,"POST","/v1/invitations/accept",201,code,firebase=next_owner,business=None)
    scope = f"business_id='{store}'"
    old = UUID(sql(f"SELECT primary_owner_id FROM businesses WHERE id='{store}'"))
    new = UUID(sql(f"SELECT user_id FROM memberships WHERE {scope} AND role='admin'"))
    for action in ("role='employee'", "status='revoked'"):
        sql(f"UPDATE memberships SET {action} WHERE {scope} AND user_id='{old}'", True)
    def handoff(target, business=store):
        return f"UPDATE businesses SET primary_owner_id='{target}' WHERE id='{business}';"
    sql(handoff(new),True)
    sql(f"UPDATE memberships SET role='owner' WHERE {scope} AND user_id='{new}'")
    sql(handoff(new,other),True)
    sql(handoff(new))
    def leave(actor):
        sql(f"BEGIN; UPDATE memberships SET status='revoked' WHERE {scope} AND user_id='{actor}';"
            " SELECT pg_sleep(0.25); COMMIT;", blocked=actor==new)
    with ThreadPoolExecutor(2) as pool:
        list(pool.map(leave,[old,new]))
    check(18036,"GET","/v1/products",403,**initial)
    check(18036,"GET","/v1/products",200,**successor)
    check(18036,"GET","/v1/products",200,firebase=founder,business=str(other))
    assert sql(f"SELECT count(*) FROM orders WHERE {scope} AND actor_id='{old}' AND id='{UUID(order['id'])}'")=="1"
    assert sql(f"SELECT count(*) FROM memberships WHERE {scope} AND role='owner' AND status='active'")=="1"
    print("Owner guard, concurrent revocation, transfer fixture, tenant isolation and order retention passed")


if __name__ == "__main__":
    run()
